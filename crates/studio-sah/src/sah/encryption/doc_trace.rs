//! A recipe's open, layer by layer, for its author: what each layer was given and made, never a key.

use zeroize::Zeroizing;

use super::*;

/// One layer's step of an open.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerTrace {
    /// The layer in words, as [`Layer::words`] says it.
    pub kind_words: String,
    pub in_len: usize,
    pub out_len: usize,
    /// The Shannon entropy of what it made, in bits a byte (0 to 8): near 8 still looks encrypted or compressed.
    pub entropy: f64,
    /// The first 16 bytes it made; none when fewer, or when 8 of them are a key file's or a key the open made.
    pub plain_head: Option<[u8; 16]>,
}

/// The bits a byte of `bytes`' byte frequencies give.
pub(crate) fn entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0u64; 256];
    bytes.iter().for_each(|&b| counts[usize::from(b)] += 1);
    let n = bytes.len() as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / n;
            -p * p.log2()
        })
        .sum()
}

/// One layer's step of [`RecipeDoc::walk`]: what it was given, and what it made or why it did not open.
pub(crate) struct Step<'a> {
    pub index: usize,
    pub layer: &'a Layer,
    pub input: &'a [u8],
    pub output: std::result::Result<&'a [u8], &'a str>,
    /// Whether 8 bytes of `bytes` are a key file's or a key the open made.
    pub shows_key: &'a dyn Fn(&[u8]) -> bool,
}

impl RecipeDoc {
    /// `file` opened one top-level layer at a time, each step given to `each`; it stops after the first layer that
    /// does not open. Keys are kept as a save keeps them, so a step can tell whether bytes show one.
    pub(crate) fn walk(&self, file: &[u8], ctx: &Context, each: &mut dyn FnMut(Step<'_>)) {
        if self.usable().is_err() {
            return;
        }
        let _host = studio_script::host_scope();
        let run = Run::new(ctx, &self.params)
            .naming(self.role_names())
            .sealing();
        // Keys under 8 bytes are not tracked by the taint, and a key-exposing or scripted recipe can put a key's bytes
        // anywhere: then every step is taken to show one (no heads, no byte hints).
        let guarded = self.exposes_keys()
            || !self.script_roles().is_empty()
            || ctx.roles.iter().any(|(_, b)| b.len() < 8);
        let shows_key = |b: &[u8]| guarded || run.taint.shows_any(b);
        let mut data = Zeroizing::new(file.to_vec());
        for (i, layer) in self.layers.iter().enumerate() {
            match layers::open(std::slice::from_ref(layer), data.clone(), &run, "") {
                Ok((next, _)) => {
                    each(Step {
                        index: i,
                        layer,
                        input: &data,
                        output: Ok(&next),
                        shows_key: &shows_key,
                    });
                    data = next;
                }
                Err(why) => {
                    each(Step {
                        index: i,
                        layer,
                        input: &data,
                        output: Err(&why),
                        shows_key: &shows_key,
                    });
                    return;
                }
            }
        }
    }

    /// `file` opened one top-level layer at a time, each layer's step said; it stops after the first layer that
    /// does not open (the steps before it are given). A head that shows 8 bytes of a key is left out.
    pub fn trace(&self, file: &[u8], ctx: &Context) -> Vec<LayerTrace> {
        let mut out = Vec::new();
        self.walk(file, ctx, &mut |s| {
            let Ok(next) = s.output else { return };
            let plain_head = next
                .get(..16)
                .filter(|h| !(s.shows_key)(h))
                .and_then(|h| <[u8; 16]>::try_from(h).ok());
            out.push(LayerTrace {
                kind_words: s.layer.words(),
                in_len: s.input.len(),
                out_len: next.len(),
                entropy: entropy(next),
                plain_head,
            });
        });
        out
    }
}
