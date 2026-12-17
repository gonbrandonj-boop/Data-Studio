//! A hit's recipes opened by the engine ([`RecipeDoc::decrypt`]), the only executor: the first whose plain bytes read
//! as an index whole is found, labelled as the engine says (a tag over all the data, each chunk's tag, or the index's
//! structure). A magic alone never verifies. What came near is kept as a near miss for the shortlist.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::super::doc::{Context, RecipeDoc, Verification, Verify};
use super::super::recipe::SizeField;
use super::super::steps::{Bytes, KeyStep};
use super::build::{Base, Ctx};
use super::keys::{self, ROLE};
use super::probe::Start;
use super::scan::{Hit, IvSrc};

/// A recipe that opened the file: which key file, the recipe (its role bound to that file), and how it was verified.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// The key file's index among those given.
    pub key_file: usize,
    /// The role the key file is bound to in `recipe`.
    pub role: String,
    pub recipe: RecipeDoc,
    pub label: Verification,
    /// The rung that found it: `profile`, `library` or `search`.
    pub rung: String,
    /// In words, quoting no key: the cipher and its frame, then the key's reading and derivation.
    pub words: String,
}

/// A candidate that came near: what passed, what failed, how near (0 to 1). Never a key's bytes, only its role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NearMiss {
    pub label: Verification,
    pub key_file: usize,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<RecipeDoc>,
    pub passed: Vec<String>,
    pub failed: String,
    pub score: f32,
    pub words: String,
}

/// The reading's bytes as its role holds them (the IV tail too).
fn role_bytes(ctx: &Ctx, hit: &Hit) -> Option<Zeroizing<Vec<u8>>> {
    let r = ctx.readings.get(hit.unit.reading)?;
    let mut all = Zeroizing::new(r.secret.to_vec());
    if let Some(t) = &r.tail {
        all.extend_from_slice(t);
    }
    Some(all)
}

/// The hit in words.
pub(super) fn words(ctx: &Ctx, hit: &Hit) -> String {
    let cipher = ctx
        .space
        .ciphers
        .get(hit.cipher)
        .map_or("?", |c| c.id.as_str());
    let iv = match hit.iv {
        IvSrc::None => String::new(),
        IvSrc::Zero => ", a zero IV".into(),
        IvSrc::KeyFileTail => ", its IV after the key in the key file".into(),
        IvSrc::KdfTail => ", its IV after the key in the derivation".into(),
        IvSrc::At { at } => format!(", its IV at byte {at}"),
    };
    let step = hit
        .step
        .map(|s| format!(" ({})", super::build::stepped_words(&s)))
        .unwrap_or_default();
    format!(
        "{cipher}-{} {:?}, data from byte {}{iv}{step}, {:?} inside; {}",
        hit.key_len * 8,
        hit.mode,
        hit.d,
        hit.start,
        keys::words(ctx.space, ctx.readings, &hit.unit)
    )
}

/// The recipe of `hit` that opens the file to the cleanest index `reads` takes (the fewest bytes of noise after it:
/// a data end too far takes some of the trailer); else what came nearest.
pub(super) fn solve(
    ctx: &Ctx,
    hit: &Hit,
    derived: &[u8],
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    stop: &dyn Fn() -> bool,
) -> Result<Found, Box<NearMiss>> {
    let file_index = ctx.readings.get(hit.unit.reading).map_or(0, |r| r.file);
    let w = words(ctx, hit);
    let near = |failed: &str, recipe: Option<RecipeDoc>, decrypted: bool| {
        Box::new(NearMiss {
            label: Verification::Unverified,
            key_file: file_index,
            role: ROLE.into(),
            recipe,
            passed: vec![format!(
                "its first plain bytes start {}",
                start_words(hit.start)
            )]
            .into_iter()
            .chain(decrypted.then(|| "the engine decrypted it whole".to_owned()))
            .collect(),
            failed: failed.to_owned(),
            score: score(hit.start) + if decrypted { 0.3 } else { 0.0 },
            words: w.clone(),
        })
    };
    let Some(base) = ctx.base(hit) else {
        return Err(near(
            "the engine cannot state this layout (a key-made nonce longer than the key file's IV or the derivation)",
            None,
            false,
        ));
    };
    let Some(role) = role_bytes(ctx, hit) else {
        return Err(near("its key reading is gone", None, false));
    };
    let roles = [(ROLE.to_owned(), role)];
    // Layouts are tried on the unit's derived bytes as the role (its IV tail after them), so a costly KDF runs once,
    // not once a layout; the one found is then opened once as stated, from the key file.
    let Some((fast_role, fast)) = fast_trial(ctx, hit, derived) else {
        return Err(near("its key reading is gone", None, false));
    };
    let fast_roles = [(ROLE.to_owned(), fast_role)];
    let context = Context::new(&fast_roles, "data.sah");
    let trial = |b: &Base| ctx.doc(hit, &fast(b), String::new());
    let mut first_doc = None;
    let mut decrypted = None;
    // The cleanest reading so far: ((no checked padding, no size field agrees, noise after the index), its layout, its
    // recipe file, its label, whether nothing follows the index, its plain bytes).
    type Best = (
        (bool, bool, usize),
        Base,
        RecipeDoc,
        Verification,
        bool,
        Zeroizing<Vec<u8>>,
    );
    let mut best: Option<Best> = None;
    let has_size_fields = !ctx.size_fields(hit.d).is_empty();
    let mut candidates: Vec<Base> = ctx.whole(hit, &base);
    if hit.mode.aead() || hit.step.is_some() {
        for (b, tl) in ctx.chunked(hit, &base) {
            if stop() {
                break;
            }
            // Two chunks' tags checked first: a wrong size, count or nonce rule fails there, for little work.
            if let Some(cut) = ctx.two_chunks(&b, tl, hit.nonce_len) {
                let Some(doc) = trial(&b) else {
                    continue;
                };
                let mut only = doc;
                only.layers.truncate(1);
                if only.decrypt(&ctx.file[..cut], &context).is_err() {
                    continue;
                }
            }
            for (e, _) in ctx.ends(hit, tl, true) {
                let mut at = b.clone();
                at.recipe.trailer = ctx.file.len() - e;
                candidates.push(at);
            }
        }
    }
    for b in candidates {
        if stop() {
            break;
        }
        let Some(doc) = trial(&b) else {
            continue;
        };
        if first_doc.is_none() {
            first_doc = ctx.doc(hit, &b, w.clone());
        }
        let Ok(opened) = doc.decrypt(ctx.file, &context) else {
            continue;
        };
        let Some(noise) = reads(&opened.plain) else {
            decrypted = decrypted.or_else(|| ctx.doc(hit, &b, w.clone()));
            continue;
        };
        // Plain bytes a hint knows, where it knows them, must be there.
        if !known_plain_agrees(ctx, &opened.plain) {
            decrypted = decrypted.or_else(|| ctx.doc(hit, &b, w.clone()));
            continue;
        }
        // A padding that checks its bytes and took off two or more is near proof (by chance about 1 in 65536); it
        // beats a reading with less noise, which a tail the format keeps can fake when bytes are left on.
        // Then an end a header size field gives beats one that leaves less noise (a cut into a tail the index keeps).
        let unchecked_pad = hit.mode.padded() && !checked_padding(ctx, hit, &b, &doc, &context);
        let sized = has_size_fields && ctx.size_agrees(hit, ctx.file.len() - b.recipe.trailer, 0);
        let rank = (unchecked_pad, has_size_fields && !sized, noise);
        // Its plain bytes are known whole when nothing follows the index, or a size field gives the data's end (and
        // any padding checked): only then is it verified by its structure; else as the cipher says (a tag, or not).
        let whole = ends_at_index(&opened.plain) || (sized && !unchecked_pad);
        let label = match whole {
            true => opened.verification.with_structure(true, Verify::Parse),
            false => opened.verification,
        };
        let done = !rank.0 && !rank.1 && whole;
        if best.as_ref().is_none_or(|(r, ..)| rank < *r) {
            best = Some((
                rank,
                b,
                doc,
                label,
                whole,
                Zeroizing::new(opened.plain.to_vec()),
            ));
        }
        if done {
            break;
        }
    }
    if let Some((_, mut b, doc, label, whole, plain)) = best {
        b.recipe.size = size_field(ctx, hit, &b, &doc, &context, &fast, &plain);
        let Some(mut doc) = ctx.doc(hit, &b, w.clone()) else {
            return Err(near("the engine cannot state this layout", None, true));
        };
        // Opened once as stated (its KDF from the key file): the very same plain bytes.
        if !doc
            .decrypt(ctx.file, &Context::new(&roles, "data.sah"))
            .is_ok_and(|o| o.plain[..] == plain[..])
        {
            return Err(near(
                "it opened on the derived key, but not as stated",
                Some(doc),
                true,
            ));
        }
        // Bytes after the index the format does not keep: the index parsed, data.saf was not checked; the product
        // shows the open as unverified, not verified by its structure.
        if !whole {
            doc.verify = Verify::None;
        }
        return Ok(Found {
            key_file: file_index,
            role: ROLE.into(),
            words: format!(
                "{}; {}",
                doc.words(),
                keys::words(ctx.space, ctx.readings, &hit.unit)
            ),
            recipe: doc,
            label,
            rung: "search".into(),
        });
    }
    Err(match decrypted {
        Some(doc) => near(
            "it decrypted, but not to an index that reads whole",
            Some(doc),
            true,
        ),
        None => near(
            "no layout of it decrypted (a tag, the padding or the size did not check)",
            first_doc,
            false,
        ),
    })
}

/// Whether nothing follows the index `plain` holds but its free list (or nothing at all).
fn ends_at_index(plain: &[u8]) -> bool {
    crate::sah::Sah::parse_plain(plain).is_ok_and(|i| i.tail.is_empty())
        || crate::sah::read::index_end(plain) == Some(plain.len())
}

/// Whether `doc`'s cipher layer has a padding that checks its bytes (PKCS#7, ANSI X.923, ISO 7816-4) and took off
/// two or more of them.
fn checked_padding(ctx: &Ctx, hit: &Hit, b: &Base, doc: &RecipeDoc, context: &Context) -> bool {
    use studio_crypt::pad::Padding;
    if !matches!(
        b.recipe.padding,
        Some(Padding::Pkcs7 | Padding::AnsiX923 | Padding::Iso7816)
    ) {
        return false;
    }
    let body = (ctx.file.len() - b.recipe.trailer).saturating_sub(hit.d);
    let mut only = doc.clone();
    only.layers.truncate(1);
    only.decrypt(ctx.file, context)
        .is_ok_and(|o| body.saturating_sub(o.plain.len()) >= 2)
}

/// Whether `plain` holds each hinted known plain bytes at the place the hint gives (hints without a place say nothing).
fn known_plain_agrees(ctx: &Ctx, plain: &[u8]) -> bool {
    ctx.hints.known_plain.iter().all(|w| match w.value.at {
        Some(at) => plain.get(at..at + w.value.bytes.len()) == Some(&w.value.bytes[..]),
        None => true,
    })
}

/// The header's size field to state, when one agrees and the engine opens `b` so to the very same plain bytes `plain`
/// (it is then written anew with each save); else none. A field that reads as a length but cuts the plain bytes
/// elsewhere (a padding left on, a tail cut off) is not taken. `doc` is `b`'s trial recipe, opened in `context`.
fn size_field(
    ctx: &Ctx,
    hit: &Hit,
    b: &Base,
    doc: &RecipeDoc,
    context: &Context,
    fast: &dyn Fn(&Base) -> Base,
    plain: &[u8],
) -> Option<SizeField> {
    let e = ctx.file.len() - b.recipe.trailer;
    // The cipher layer's own plain length: past its padding, before any codec.
    let cipher_len = {
        let mut only = doc.clone();
        only.layers.truncate(1);
        only.decrypt(ctx.file, context).ok().map(|o| o.plain.len())
    };
    ctx.size_field(hit, e, cipher_len)
        .into_iter()
        .find(|field| {
            let mut sized = b.clone();
            sized.recipe.size = Some(*field);
            ctx.doc(hit, &fast(&sized), String::new()).is_some_and(|d| {
                d.decrypt(ctx.file, context)
                    .is_ok_and(|o| o.plain[..] == plain[..])
            })
        })
}

/// The trial role (the unit's derived bytes, then the reading's IV tail) and how a layout's key and IV steps read it.
#[allow(clippy::type_complexity)]
fn fast_trial(
    ctx: &Ctx,
    hit: &Hit,
    derived: &[u8],
) -> Option<(Zeroizing<Vec<u8>>, Box<dyn Fn(&Base) -> Base>)> {
    let reading = ctx.readings.get(hit.unit.reading)?;
    let mut role = Zeroizing::new(derived.to_vec());
    let tail_at = role.len();
    if let Some(t) = &reading.tail {
        role.extend_from_slice(t);
    }
    let kdf_iv = hit.iv == IvSrc::KdfTail;
    let file_iv = hit.iv == IvSrc::KeyFileTail;
    let read = |last: Option<&KeyStep>, at: Option<usize>| -> Vec<KeyStep> {
        let Some(KeyStep::Slice { at: a, len }) = last else {
            return Vec::new();
        };
        vec![
            KeyStep::Bytes {
                bytes: Bytes::Role { role: ROLE.into() },
            },
            KeyStep::Slice {
                at: at.unwrap_or(*a),
                len: *len,
            },
        ]
    };
    Some((
        role,
        Box::new(move |b: &Base| {
            let mut t = b.clone();
            t.key = read(b.key.last(), None);
            if kdf_iv {
                t.iv = read(b.iv.last(), None);
            } else if file_iv {
                t.iv = read(b.iv.last(), Some(tail_at));
            }
            t
        }),
    ))
}

fn start_words(s: Start) -> &'static str {
    match s {
        Start::Sah => "an index",
        Start::Zlib => "a zlib stream",
        Start::Deflate => "a deflate stream",
        Start::Gzip => "a gzip stream",
        Start::Zstd => "a zstd frame",
        Start::Lz4Frame => "an LZ4 frame",
    }
}

/// How much a first-bytes match says by itself.
fn score(s: Start) -> f32 {
    match s {
        Start::Sah => 0.6,
        Start::Zstd | Start::Lz4Frame => 0.5,
        Start::Gzip => 0.45,
        Start::Zlib => 0.4,
        Start::Deflate => 0.3,
    }
}
