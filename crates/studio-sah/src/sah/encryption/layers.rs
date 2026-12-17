//! A recipe file's layers, each one step the server took, read outermost first and written back innermost first:
//! a cipher ([`Recipe`]: any block cipher in any mode, or a stream cipher), a codec, a xor pattern, reversing, a
//! bytewise cipher, text armor, shuffled blocks, a layer over parts of the bytes, a group, a sandboxed script.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use studio_crypt::bytewise::{self, ByteScheme};
use studio_crypt::codec::{self, Codec, SizePrefix};
use studio_crypt::keytext::SecretBytes;
use zeroize::Zeroizing;

use super::defaults::{is_default, is_false};
use super::doc::{Kept, MAX_OUTPUT, ScriptLang, cut};
use super::recipe::{Int, Iv, Pad, Pos, Range, Recipe, SboxBytes};
use super::schema as mirror;
use super::script_layer;
use super::steps::{
    Bytes, Derived, KeyStep, Run, bytes_of, fresh_spans, reads_file, run_steps_once,
};
use super::text::TextForm;

/// The most runs a partial layer makes when each range runs alone, and the most blocks a shuffle moves.
pub(crate) const MAX_RUNS: usize = 1 << 16;
const MAX_BLOCKS: usize = 1 << 22;
/// The most runs partial layers make in one open, all of them however nested.
const MAX_ALL_RUNS: usize = 1 << 18;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
#[allow(clippy::large_enum_variant)] // a recipe is kept by value in its cipher layer; boxing it would change every caller
pub enum Layer {
    /// A cipher as `recipe` says (`"kind": "aes"` and `"stream"` read as this), its key file's bytes made by `key`
    /// (the `key` role's bytes when empty), its IV by `iv` when the recipe takes it from the key file
    /// (an IV of kind `fromKey`), and an AES S-box of 256 bytes by `sbox` when it has one.
    #[serde(alias = "aes", alias = "stream")]
    Cipher {
        recipe: Recipe,
        #[serde(default)]
        key: Vec<KeyStep>,
        #[serde(default)]
        iv: Vec<KeyStep>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sbox: Vec<KeyStep>,
    },
    /// Compressed bytes (`"kind": "inflate"` reads as this): a codec's name, or `studio_crypt`'s codec with its
    /// settings. Decoding stops at the output bound, whatever the bytes say.
    #[serde(alias = "inflate")]
    Codec {
        codec: CodecSpec,
        /// The plain size before the compressed bytes (`{"width": 4}`: 4 bytes, little-endian), checked when read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<Int>,
    },
    /// The bytes xor a pattern (never a role's key bytes).
    Xor { with: Bytes },
    /// The bytes in reverse order; with `bits`, the whole stream reversed bit by bit (each byte's bits too).
    Reverse {
        #[serde(default, skip_serializing_if = "is_false")]
        bits: bool,
    },
    /// A bytewise cipher (`studio_crypt::bytewise`), its key, when it takes one, made by `key`.
    Bytewise {
        scheme: Scheme,
        #[serde(default)]
        key: Vec<KeyStep>,
    },
    /// The bytes kept as text: base64 or hex, perhaps in lines.
    Armor { text: TextForm },
    /// Blocks of `block` bytes stored in another order (a last short block stays last); a keyed order's key made by
    /// `key`.
    Shuffle {
        block: usize,
        order: Order,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        key: Vec<KeyStep>,
    },
    /// `layers` over some of the bytes, the rest as they are: each range by itself, or all of them `joined` as one.
    /// The inner layers keep the length, but over one range to the end.
    Partial {
        ranges: Ranges,
        #[serde(default, skip_serializing_if = "is_false")]
        joined: bool,
        layers: Vec<Layer>,
    },
    /// Layers as one (a partial layer's, or to be named together).
    Group { layers: Vec<Layer> },
    /// A frame around the bytes: the `head` fields, the bytes, the `tail` fields, then zeros to a multiple of `align`
    /// bytes from the frame's start (a length field in the head then says where the bytes end). Every field is
    /// checked when read and written anew when saved.
    Frame {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        head: Vec<Field>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tail: Vec<Field>,
        #[serde(default, skip_serializing_if = "is_default")]
        align: usize,
    },
    /// `layers` over bytes of at least `min` bytes only: shorter ones are kept as they are (small entries left
    /// plain). Read, the stored length decides; saved, the plain length (a save that would store fewer than `min`
    /// bytes for plain bytes of `min` or more is refused, as it would read back as left plain).
    MinSize { min: usize, layers: Vec<Layer> },
    /// A sandboxed script run by `studio_script` (`fn decode(level)` writing `output(..)`, and `fn encode(level)` to
    /// write back; Rhai, or a WebAssembly module as base64). It runs only when the recipe's owner turned scripts on,
    /// and sees the key bytes of the roles in `roles` only (none when empty), as its `key(i)` in that order.
    Script {
        source: String,
        #[serde(default, skip_serializing_if = "is_default")]
        lang: ScriptLang,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        roles: Vec<String>,
    },
}

/// A codec: an older recipe's name, or `studio_crypt`'s codec and its settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CodecSpec {
    Name(CodecName),
    Full(#[schemars(with = "mirror::Codec")] Codec),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CodecName {
    Zlib,
    Deflate,
    Zstd,
    Lz4Frame,
    /// An LZ4 block after its plain size (`u32`, little-endian).
    Lz4Block,
}

impl CodecSpec {
    pub fn codec(&self) -> Codec {
        match self {
            Self::Full(c) => c.clone(),
            Self::Name(CodecName::Zlib) => Codec::Zlib { level: None },
            Self::Name(CodecName::Deflate) => Codec::Deflate { level: None },
            Self::Name(CodecName::Zstd) => Codec::Zstd { level: None },
            Self::Name(CodecName::Lz4Frame) => Codec::Lz4Frame,
            Self::Name(CodecName::Lz4Block) => Codec::Lz4Block {
                size_prefix: SizePrefix::U32le,
            },
        }
    }
}

/// A bytewise cipher, its key (for those that take one) from the layer's key steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Scheme {
    /// `c = p xor k`, the key repeated.
    Xor,
    /// `c = p + k` (mod 256), the key repeated.
    Add,
    /// `c = p - k` (mod 256), the key repeated.
    Sub,
    /// Each byte rotated left by `bits` (0 to 7). No key.
    RotateLeft { bits: u8 },
    /// Each byte rotated left by its key byte's low 3 bits.
    RotateByKey,
    /// `c = p xor k xor` the byte stored before it (`seed` before the first).
    XorChain { seed: u8 },
    /// `c = p + k +` the byte stored before it (mod 256; `seed` before the first).
    AddChain { seed: u8 },
    /// Xor with a linear congruential generator's bytes: before each byte `state = state × mul + inc` (mod 2^32),
    /// its byte number `shift` (0 to 3, from the low byte) taken. No key.
    Lcg {
        mul: u32,
        inc: u32,
        seed: u32,
        shift: u8,
    },
    /// Xor with the low byte of each output of Marsaglia's xorshift32 (13, 17, 5); `seed` not 0. No key.
    Xorshift32 { seed: u32 },
    /// Xor with the low byte of each tempered output of MT19937 seeded by `init_genrand(seed)`. No key.
    Mt19937 { seed: u32 },
    /// `c = p xor k xor` the byte's position (mod 256).
    PositionXor,
    /// Each byte through a substitution table: the layer's key, 256 bytes, a permutation (`c = key[p]`).
    Sbox,
    /// Each `width`-byte word's bytes reversed (2, 4 or 8; a last short word kept).
    SwapBytes { width: usize },
    /// Each byte plus the key's byte, then rotated left by `bits` (0 to 7): `c = rotl(p + k, bits)`.
    AddRotate { bits: u8 },
    /// Each byte less the plain byte before it (delta coding; the first less 0).
    Delta,
    /// XXTEA (corrected block TEA) over all the bytes as one block (at least 8 bytes, a multiple of 4), its key the
    /// layer's 16 bytes; words little-endian unless `bigEndian`.
    Xxtea {
        #[serde(default, rename = "bigEndian", skip_serializing_if = "is_false")]
        big_endian: bool,
    },
    /// A random-number generator's bytes (made as the lcg, xorshift32 and mt19937 schemes make them), combined with
    /// each byte by `combine` (xor unless said: add or sub, as the bytes are encrypted). Its seed is `seed`, or else
    /// the first 4 bytes of the layer's key, little-endian.
    Prng {
        generator: Gen,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seed: Option<u32>,
        #[serde(default, skip_serializing_if = "is_default")]
        combine: Combine,
    },
}

/// A random-number generator of the prng scheme (its seed the scheme's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Gen {
    /// As the lcg scheme's: `shift` 0 to 3.
    Lcg {
        mul: u32,
        inc: u32,
        shift: u8,
    },
    /// Seed not 0.
    Xorshift32,
    Mt19937,
}

/// How a generated byte is combined with a plain one when encrypting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Combine {
    #[default]
    Xor,
    /// Added (mod 256).
    Add,
    /// Taken away (mod 256).
    Sub,
}

impl Scheme {
    pub(crate) fn keyed(&self) -> bool {
        matches!(
            self,
            Self::Xor
                | Self::Add
                | Self::Sub
                | Self::RotateByKey
                | Self::XorChain { .. }
                | Self::AddChain { .. }
                | Self::PositionXor
                | Self::Prng { seed: None, .. }
                | Self::Xxtea { .. }
                | Self::Sbox
                | Self::AddRotate { .. }
        )
    }

    pub(crate) fn with(&self, key: Option<SecretBytes>) -> Option<ByteScheme> {
        Some(match (self.clone(), key) {
            (Self::Xor, Some(key)) => ByteScheme::Xor { key },
            (Self::Add, Some(key)) => ByteScheme::Add { key },
            (Self::Sub, Some(key)) => ByteScheme::Sub { key },
            (Self::RotateByKey, Some(key)) => ByteScheme::RotateByKey { key },
            (Self::XorChain { seed }, Some(key)) => ByteScheme::XorChain { key, seed },
            (Self::AddChain { seed }, Some(key)) => ByteScheme::AddChain { key, seed },
            (Self::PositionXor, Some(key)) => ByteScheme::PositionXor { key },
            (Self::RotateLeft { bits }, None) => ByteScheme::RotateLeft { bits },
            (
                Self::Lcg {
                    mul,
                    inc,
                    seed,
                    shift,
                },
                None,
            ) => ByteScheme::Lcg {
                mul,
                inc,
                seed,
                shift,
            },
            (Self::Xorshift32 { seed }, None) => ByteScheme::Xorshift32 { seed },
            (Self::Mt19937 { seed }, None) => ByteScheme::Mt19937 { seed },
            _ => return None,
        })
    }
}

/// The order a shuffle stores blocks in: stored block `j` is plain block `order(j)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Order {
    /// Last first.
    Reverse,
    /// Plain block `j × step mod n` (`step` and the block count share no factor).
    Stride { step: usize },
    /// Plain block `j xor with` (itself when that is past the last).
    XorIndex { with: usize },
    /// A table before the blocks: their count, then each stored block's plain number. Written back, the table read
    /// is kept while the count is, else the blocks are stored in order.
    Table { count: Int, entry: Int },
    /// Dealt into `ways` piles, stored one pile after another: plain blocks 0, k, 2k, …, then 1, k + 1, ….
    Deal { ways: usize },
    /// Sorted by the HMAC of each plain block's number (4 bytes, little-endian) under the layer's key.
    Keyed {
        #[schemars(with = "mirror::HashId")]
        hash: studio_crypt::hash::HashId,
    },
}

/// The ranges a partial layer runs over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Ranges {
    /// The first `len` bytes (all, when fewer).
    First { len: usize },
    /// From `start`, in every `block` bytes the first `len`.
    Every {
        block: usize,
        len: usize,
        #[serde(default)]
        start: usize,
    },
    /// These ranges, in order, apart.
    List { ranges: Vec<Range> },
    /// From `pos` to the end: the inner layers may change its length.
    From { pos: Pos },
}

impl Ranges {
    /// The ranges in bytes of `len`.
    fn resolve(&self, len: usize) -> Result<Vec<std::ops::Range<usize>>, String> {
        Ok(match self {
            Self::First { len: n } => std::iter::once(0..(*n).min(len)).collect(),
            Self::Every {
                block,
                len: n,
                start,
            } => {
                let start = (*start).min(len);
                let count = (len - start).div_ceil((*block).max(1));
                if count > MAX_RUNS * 16 {
                    return Err("a partial layer has too many ranges".into());
                }
                (0..count)
                    .map(|i| {
                        let a = start.saturating_add(i.saturating_mul(*block)).min(len);
                        a..a.saturating_add(*n).min(len)
                    })
                    .collect()
            }
            Self::List { ranges } => {
                let mut out: Vec<std::ops::Range<usize>> = Vec::new();
                for r in ranges {
                    let r = r.resolve(len).ok_or("a range lies outside the bytes")?;
                    if out.iter().any(|o| o.start < r.end && r.start < o.end) {
                        return Err("a partial layer's ranges overlap".into());
                    }
                    out.push(r);
                }
                out
            }
            Self::From { pos } => {
                let at = pos
                    .offset(len)
                    .filter(|&a| a <= len)
                    .ok_or("its range lies outside the bytes")?;
                std::iter::once(at..len).collect()
            }
        })
    }
}

impl Layer {
    /// Whether it keeps the bytes' length, as a partial layer's inner layers over fixed ranges must.
    pub(crate) fn keeps_length(&self) -> bool {
        match self {
            Self::Xor { .. } | Self::Reverse { .. } | Self::Bytewise { .. } => true,
            Self::Shuffle { order, .. } => !matches!(order, Order::Table { .. }),
            Self::Group { layers } => layers.iter().all(Self::keeps_length),
            Self::Frame { .. } | Self::MinSize { .. } => false,
            Self::Partial { ranges, layers, .. } => {
                !matches!(ranges, Ranges::From { .. }) && layers.iter().all(Self::keeps_length)
            }
            Self::Cipher { recipe: r, .. } => {
                r.header == 0
                    && r.trailer == 0
                    && !r.aead()
                    && r.chunk.is_none()
                    && r.size.is_none()
                    && r.mac.is_none()
                    && r.text.is_none()
                    && !matches!(r.iv, Iv::At { .. })
                    && matches!(
                        r.pad(),
                        None | Some(Pad::Std(studio_crypt::pad::Padding::None))
                    )
            }
            Self::Codec { .. } | Self::Armor { .. } | Self::Script { .. } => false,
        }
    }

    /// Why it cannot be written back, naming it, if it cannot.
    pub(crate) fn read_only_reason(&self, at: &str) -> Option<String> {
        match self {
            Self::Script { source, lang, .. } if !script_layer::has_encode(source, *lang) => Some(
                format!("layer {at} (a script) has no `encode`, so it cannot be written back"),
            ),
            Self::Cipher { recipe, sbox, .. } => {
                // An S-box read past the header (the data, the trailer, from the end) is read from bytes a save
                // writes anew: the file written back would read another.
                let moves = spans_of_steps(sbox)
                    .iter()
                    .any(|(p, n)| p.from_end || p.at.saturating_add(*n) > recipe.header);
                let why = match moves {
                    true => Some(
                        "its S-box is read from bytes a save writes anew: it opens read only"
                            .into(),
                    ),
                    false => recipe.write_reason(),
                };
                why.map(|why| format!("layer {at} (a cipher): {why}"))
            }
            Self::Partial {
                ranges: Ranges::From { pos },
                layers,
                ..
            } if pos.from_end && !layers.iter().all(Self::keeps_length) => Some(format!(
                "layer {at} changes the length of a range counted from the end, so a save could not find it again: it opens read only"
            )),
            Self::Partial { ranges, layers, .. }
                if !matches!(ranges, Ranges::From { .. })
                    && !layers.iter().all(Self::keeps_length) =>
            {
                Some(format!(
                    "layer {at} changes the length of its ranges, so a save could not find them again: it opens read only"
                ))
            }
            Self::Group { layers }
            | Self::Partial { layers, .. }
            | Self::MinSize { layers, .. } => layers
                .iter()
                .enumerate()
                .find_map(|(i, l)| l.read_only_reason(&format!("{at}.{}", i + 1))),
            _ => None,
        }
    }

    /// Whether a tag or an HMAC over all it opens checks it (or a group's layer): not one in a partial layer.
    pub(crate) fn tags_all(&self) -> bool {
        match self {
            Self::Cipher { recipe, .. } => recipe.aead() || recipe.mac_covers_all(),
            Self::Group { layers } => layers.iter().any(Self::tags_all),
            _ => false,
        }
    }

    /// In words, for the dialog and the CLI.
    pub fn words(&self) -> String {
        match self {
            Self::Cipher { recipe, .. } => recipe.cipher_words(key_bits(recipe)),
            Self::Codec { codec, size: None } => format!("{} compressed", codec.codec().name()),
            Self::Codec {
                codec,
                size: Some(_),
            } => {
                format!("{} compressed after its size", codec.codec().name())
            }
            Self::Frame { .. } => "framed".into(),
            Self::MinSize { min, layers } => format!(
                "from {min} bytes: {}",
                layers
                    .iter()
                    .map(Self::words)
                    .collect::<Vec<_>>()
                    .join(", then ")
            ),
            Self::Xor { .. } => "xored with a pattern".into(),
            Self::Reverse { bits: false } => "reversed".into(),
            Self::Reverse { bits: true } => "reversed bit by bit".into(),
            Self::Bytewise { scheme, .. } => format!("a bytewise cipher ({scheme:?})")
                .split(' ')
                .take(4)
                .collect::<Vec<_>>()
                .join(" "),
            Self::Armor { text } => format!("kept as {} text", text.kind.name()),
            Self::Shuffle { block, .. } => format!("{block}-byte blocks shuffled"),
            Self::Partial { layers, .. } => format!(
                "partly: {}",
                layers
                    .iter()
                    .map(Self::words)
                    .collect::<Vec<_>>()
                    .join(", then ")
            ),
            Self::Group { layers } => layers
                .iter()
                .map(Self::words)
                .collect::<Vec<_>>()
                .join(", then "),
            Self::Script { .. } => "a script".into(),
        }
    }
}

/// The key's bits a recipe's words name: its derived key's; a raw key's when its cipher takes one length only (twice
/// that for XTS's and SIV's two keys), else none.
fn key_bits(r: &Recipe) -> Option<usize> {
    use super::recipe::{Kdf, Mode};
    match &r.kdf {
        Kdf::Sha256 { len }
        | Kdf::Hkdf { len, .. }
        | Kdf::Pbkdf2 { len, .. }
        | Kdf::Digest { len, .. }
        | Kdf::Evp { len, .. } => Some(len * 8),
        Kdf::Raw => match studio_crypt::block::key_lengths(&r.cipher)[..] {
            [one] if matches!(r.mode, Mode::Xts | Mode::Siv) => Some(one * 16),
            [one] => Some(one * 8),
            _ => None,
        },
    }
}

type Data = Zeroizing<Vec<u8>>;

fn too_long(data: Data) -> Result<Data, String> {
    if data.len() > MAX_OUTPUT {
        return Err(format!("a layer gives at most {MAX_OUTPUT} bytes"));
    }
    Ok(data)
}

/// `data` read through `layers`, outermost first, and what each kept; `at` names the list (`""` the recipe's, `"2."`
/// a second layer's own).
pub(crate) fn open(
    layers: &[Layer],
    mut data: Data,
    run: &Run,
    at: &str,
) -> Result<(Data, Vec<Kept>), String> {
    let mut kept = Vec::with_capacity(layers.len());
    for (i, layer) in layers.iter().enumerate() {
        let name = format!("{at}{}", i + 1);
        let fail = |why: String| format!("layer {name}: {why}");
        let (next, k) = open_one(layer, &data, run, &name).map_err(fail)?;
        data = too_long(next).map_err(fail)?;
        if !layer.keeps_length() {
            run.clean.set(false);
        }
        kept.push(k);
    }
    Ok((data, kept))
}

/// `plain` written back through `layers`, innermost first, with what reading kept (or a new layer's own).
pub(crate) fn seal(
    layers: &[Layer],
    plain: Data,
    run: &Run,
    kept: &[Kept],
    at: &str,
) -> Result<Data, String> {
    let mut data = plain;
    for (i, layer) in layers.iter().enumerate().rev() {
        let name = format!("{at}{}", i + 1);
        let fail = |why: String| format!("layer {name}: {why}");
        let k = kept.get(i).cloned().unwrap_or_else(|| fresh(layer));
        data = too_long(seal_one(layer, &data, run, &k, &name).map_err(fail)?).map_err(fail)?;
    }
    Ok(data)
}

/// Each cipher layer of `layers`, inner ones too: its recipe and key steps.
pub(crate) fn each_cipher(layers: &[Layer], f: &mut impl FnMut(&Recipe, &[KeyStep])) {
    each_layer(layers, &mut |_, l| {
        if let Layer::Cipher { recipe, key, .. } = l {
            f(recipe, key);
        }
    });
}

/// Each key, IV and S-box step list of `layers`, with the layer's name, inner layers' too.
pub(crate) fn each_key_steps(layers: &[Layer], f: &mut impl FnMut(&str, &[KeyStep])) {
    each_layer(layers, &mut |name, l| match l {
        Layer::Cipher { key, iv, sbox, .. } => {
            for steps in [key, iv, sbox] {
                f(name, steps);
            }
        }
        Layer::Bytewise { key, .. } | Layer::Shuffle { key, .. } => f(name, key),
        _ => {}
    });
}

/// Whether the layer that opens last (the plain bytes come from it) is a cipher filling its last block with zeros
/// (no padding): read again, its plain bytes may end in more. Zeros a layer before it made are other layers' bytes.
pub(crate) fn zero_fills(layers: &[Layer]) -> bool {
    match layers.last() {
        Some(Layer::Cipher { recipe, .. }) => recipe.pad() == Some(Pad::ZeroFill),
        Some(Layer::Group { layers }) => zero_fills(layers),
        _ => false,
    }
}

/// Whether any layer, however deep, combines bytes made from a role with the data it runs over: a keyed bytewise
/// layer whose key steps carry a role's bytes (none: the `key` role's own), or a script given roles. Anyone who knows
/// part of what such a layer works on can recover its key, whatever ciphers lie around it: how much a cipher hides
/// cannot be told from a recipe (a key that drops the role, a byte of a hash, a CRC, a weak variant), so none is
/// counted. Literal keys (text, hex, params) are fixed format values, not secrets.
pub(crate) fn exposes_keys(layers: &[Layer]) -> bool {
    let mut exposes = false;
    each_layer(layers, &mut |_, l| {
        exposes |= match l {
            Layer::Bytewise { scheme, key } => scheme.keyed() && super::steps::tainted(key, true),
            Layer::Script { roles, .. } => !roles.is_empty(),
            _ => false,
        };
    });
    exposes
}

/// A bytewise layer's key `k`, made by `steps`, kept as the key it shows when a role's bytes flow into it (a literal
/// key is a format value, written freely).
fn exposed(steps: &[KeyStep], k: &[u8], run: &Run) {
    if super::steps::tainted(steps, true) {
        run.taint.add_exposed(k);
    }
}

/// Each layer of `layers` (inner ones too) with its name.
pub(crate) fn each_layer(layers: &[Layer], f: &mut impl FnMut(&str, &Layer)) {
    fn walk(layers: &[Layer], at: &str, f: &mut impl FnMut(&str, &Layer)) {
        for (i, l) in layers.iter().enumerate() {
            let name = format!("{at}{}", i + 1);
            f(&name, l);
            if let Layer::Partial { layers, .. }
            | Layer::Group { layers }
            | Layer::MinSize { layers, .. } = l
            {
                walk(layers, &format!("{name}."), f);
            }
        }
    }
    walk(layers, "", f);
}

/// Each xor layer's pattern, with the layer's name.
pub(crate) fn each_xor(layers: &[Layer], f: &mut impl FnMut(&str, &Bytes)) {
    each_layer(layers, &mut |at, l| {
        if let Layer::Xor { with } = l {
            f(at, with);
        }
    });
}

/// Each script layer's roles, with the layer's name.
pub(crate) fn each_script(layers: &[Layer], f: &mut impl FnMut(&str, &[String])) {
    each_layer(layers, &mut |at, l| {
        if let Layer::Script { roles, .. } = l {
            f(at, roles);
        }
    });
}

/// Whether a key in `layers` is made from the bytes it is run over (a partial layer's ranges each make their own).
pub(crate) fn keyed_by_bytes(layers: &[Layer]) -> bool {
    let mut any = false;
    each_key_steps(layers, &mut |_, steps| any |= reads_file(steps));
    any || layers.iter().any(|l| match l {
        Layer::Cipher { recipe, .. } => recipe.kdf_reads_file(),
        Layer::Partial { layers, .. } | Layer::Group { layers } | Layer::MinSize { layers, .. } => {
            keyed_by_bytes(layers)
        }
        _ => false,
    })
}

/// What a layer keeps when nothing was read for it: an empty header and trailer, no table.
pub(crate) fn fresh(layer: &Layer) -> Kept {
    match layer {
        Layer::Cipher { recipe, .. } => Kept::Cipher {
            head: vec![0; recipe.header],
            tail: vec![0; recipe.trailer],
        },
        Layer::Group { layers } | Layer::MinSize { layers, .. } => {
            Kept::Inner(layers.iter().map(fresh).collect())
        }
        Layer::Partial { .. } => Kept::Runs(Vec::new()),
        _ => Kept::None,
    }
}

fn open_one(layer: &Layer, data: &[u8], run: &Run, at: &str) -> Result<(Data, Kept), String> {
    Ok(match layer {
        Layer::Cipher {
            recipe,
            key,
            iv,
            sbox,
        } => open_cipher(recipe, key, iv, sbox, data, run)?,
        Layer::Codec { codec, size } => {
            let codec = codec.codec();
            let out = match decode_sized(&codec, *size, data) {
                Ok(out) => out,
                // Read after the archive opened: what the stream gave before its end, its size not confirmed.
                Err(why) if run.ctx.salvage => match cut_short(&codec, *size, data) {
                    Some(out) => {
                        let label = format!(
                            "layer {at} (a codec): {} (cut short): {why}",
                            super::doc::PLAIN_SIZE_UNCONFIRMED
                        );
                        return Ok((out, Kept::Unconfirmed(label)));
                    }
                    None => return Err(why),
                },
                Err(why) => return Err(why),
            };
            let kept = match left_over(&codec, *size, data, &out) {
                Some(why) => Kept::Unconfirmed(format!("layer {at} (a codec): {why}")),
                None => Kept::None,
            };
            (out, kept)
        }
        Layer::Frame { head, tail, align } => (unframe(head, tail, *align, data)?, Kept::None),
        Layer::MinSize { min, .. } if data.len() < *min => {
            (Zeroizing::new(data.to_vec()), Kept::Inner(Vec::new()))
        }
        Layer::MinSize { layers, .. } => {
            let (out, kept) = open(
                layers,
                Zeroizing::new(data.to_vec()),
                run,
                &format!("{at}."),
            )?;
            (out, Kept::Inner(kept))
        }
        Layer::Xor { with } => {
            let (key, kept) = file_key(&spans_of_bytes(with), data, run, |src| {
                bytes_of(with, run, src)
            })?;
            (xor(data, &key)?, kept)
        }
        Layer::Reverse { bits } => (reverse(data, *bits), Kept::None),
        Layer::Bytewise { scheme, key } => {
            let (k, kept) = match scheme.keyed() {
                // Its key is combined with the data: kept as direct ([`super::leak`]).
                true => file_key(&spans_of_steps(key), data, run, |src| {
                    run_steps_once(key, run, src, true).inspect(|k| exposed(key, k, run))
                })?,
                false => (Zeroizing::new(Vec::new()), Kept::None),
            };
            (bytewise_run(scheme, &k, data, false)?, kept)
        }
        Layer::Armor { text } => (
            Zeroizing::new(text.decode(data).ok_or("its text does not decode")?),
            Kept::None,
        ),
        Layer::Shuffle { block, order, key } => {
            let k = shuffle_key(*order, key, run, data)?;
            let (out, table) = unshuffle(*block, *order, data, &k)?;
            (out, Kept::Shuffle(table))
        }
        Layer::Partial {
            ranges,
            joined,
            layers,
        } => {
            let (out, runs) = partial(ranges, *joined, layers, data, run, at, None)?;
            (out, Kept::Runs(runs))
        }
        Layer::Group { layers } => {
            let (out, kept) = open(
                layers,
                Zeroizing::new(data.to_vec()),
                run,
                &format!("{at}."),
            )?;
            (out, Kept::Inner(kept))
        }
        Layer::Script {
            source,
            lang,
            roles,
        } => (
            script_layer::run(source, *lang, roles, data, &[], true, run)?,
            // What it held, read by its `encode` to write a header, trailer or IV back.
            Kept::Stored(Zeroizing::new(data.to_vec())),
        ),
    })
}

fn seal_one(layer: &Layer, data: &[u8], run: &Run, kept: &Kept, at: &str) -> Result<Data, String> {
    Ok(match (layer, kept) {
        (
            Layer::Cipher {
                recipe,
                key,
                iv,
                sbox,
            },
            Kept::Cipher { head, tail },
        ) => seal_cipher(recipe, key, iv, sbox, head, tail, data, run)?,
        (Layer::Cipher { .. }, _) => return Err("it was not read with this recipe".into()),
        (Layer::Codec { codec, size }, _) => encode_sized(&codec.codec(), *size, data)?,
        (Layer::Frame { head, tail, align }, _) => frame(head, tail, *align, data)?,
        (Layer::MinSize { min, .. }, _) if data.len() < *min => Zeroizing::new(data.to_vec()),
        (Layer::MinSize { min, layers }, k) => {
            let inner = match k {
                Kept::Inner(i) => i.as_slice(),
                _ => &[],
            };
            let out = seal(
                layers,
                Zeroizing::new(data.to_vec()),
                run,
                inner,
                &format!("{at}."),
            )?;
            if out.len() < *min {
                return Err(format!(
                    "it would store {} bytes, fewer than {min}, which read back as left plain",
                    out.len()
                ));
            }
            out
        }
        (Layer::Xor { with }, k) => xor(
            data,
            &key_again(&spans_of_bytes(with), k, || bytes_of(with, run, data))?,
        )?,
        (Layer::Reverse { bits }, _) => reverse(data, *bits),
        (Layer::Bytewise { scheme, key }, k) => {
            let k = match scheme.keyed() {
                true => key_again(&spans_of_steps(key), k, || {
                    run_steps_once(key, run, data, true).inspect(|k| exposed(key, k, run))
                })?,
                false => Zeroizing::new(Vec::new()),
            };
            bytewise_run(scheme, &k, data, true)?
        }
        (Layer::Armor { text }, _) => Zeroizing::new(text.encode(data)),
        (Layer::Shuffle { block, order, key }, k) => {
            let key = shuffle_key(*order, key, run, data)?;
            let table = match k {
                Kept::Shuffle(t) => t.as_deref(),
                _ => None,
            };
            shuffle(*block, *order, data, table, &key)?
        }
        (
            Layer::Partial {
                ranges,
                joined,
                layers,
            },
            k,
        ) => {
            let runs = match k {
                Kept::Runs(r) => r.as_slice(),
                _ => &[],
            };
            partial(ranges, *joined, layers, data, run, at, Some(runs))?.0
        }
        (Layer::Group { layers }, k) => {
            let inner = match k {
                Kept::Inner(i) => i.as_slice(),
                _ => &[],
            };
            seal(
                layers,
                Zeroizing::new(data.to_vec()),
                run,
                inner,
                &format!("{at}."),
            )?
        }
        (
            Layer::Script {
                source,
                lang,
                roles,
            },
            k,
        ) => {
            let stored = match k {
                Kept::Stored(b) => b.as_slice(),
                _ => &[],
            };
            script_layer::run(source, *lang, roles, data, stored, false, run)?
        }
    })
}

#[path = "layers_bytes.rs"]
mod bytes;
#[path = "layers_cipher.rs"]
mod cipher;
#[path = "layers_frame.rs"]
mod framing;
#[path = "layers_partial.rs"]
mod partial;

use bytes::*;
use cipher::*;
pub(crate) use cipher::{derive, sbox_of};
pub use framing::Field;
pub(crate) use framing::frame_ok;
use framing::*;
use partial::*;
