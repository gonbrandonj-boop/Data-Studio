//! Why a recipe does not open a file, said for its author: the first layer that fails and why, the last layer whose
//! bytes look structured, and hints, each with a JSON Patch (RFC 6902) of the recipe the editor can apply in one click.
//! Nothing here holds key bytes: hints say offsets, lengths and names only.

use serde::Serialize;
use serde_json::{Value, json};

use super::doc::{Context, LayerTrace, RecipeDoc, Target, TraceStep, entropy};
use crate::sah::Sah;

/// Below this many bits a byte, bytes read as structured (text, an index, tables), not encrypted or compressed.
const LOW_ENTROPY: f64 = 6.0;
/// Above this many, bytes still read as random.
const HIGH_ENTROPY: f64 = 7.5;
/// How far into a layer's bytes a magic or an index start is looked for.
const LOOK: usize = 64;

/// A codec's stream start: its name in a recipe, and its first bytes.
const MAGICS: [(&str, &[u8]); 8] = [
    ("zlib", &[0x78, 0x9c]),
    ("zlib", &[0x78, 0xda]),
    ("zlib", &[0x78, 0x01]),
    ("gzip", &[0x1f, 0x8b, 0x08]),
    ("zstd", &[0x28, 0xb5, 0x2f, 0xfd]),
    ("xz", &[0xfd, b'7', b'z', b'X', b'Z', 0]),
    ("bzip2", b"BZh"),
    ("lz4Frame", &[0x04, 0x22, 0x4d, 0x18]),
];

/// One hint: what it is, in words, and a patch of the recipe that tries it (none when no one change does).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hint {
    pub kind: &'static str,
    pub message: String,
    pub suggested_patch: Option<Value>,
}

/// The layer that did not open, counted from 1, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failing {
    pub layer: usize,
    pub kind_words: String,
    pub reason: String,
}

/// The last layer (from 1) whose bytes look structured, and what makes them so.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Structured {
    pub layer: usize,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearMiss {
    /// Whether every layer opened (and, for an index, the index parses).
    pub opened: bool,
    #[serde(skip)]
    pub layers: Vec<LayerTrace>,
    pub failing: Option<Failing>,
    pub last_structured: Option<Structured>,
    pub hints: Vec<Hint>,
}

/// The first codec magic in `bytes` within `LOOK` bytes: its codec and offset.
fn magic(bytes: &[u8]) -> Option<(&'static str, usize)> {
    (0..bytes.len().min(LOOK)).find_map(|at| {
        MAGICS
            .iter()
            .find(|(_, m)| bytes[at..].starts_with(m))
            .map(|(name, _)| (*name, at))
    })
}

/// Where an index parses in `bytes`, from 0 to `LOOK`.
fn index_at(bytes: &[u8]) -> Option<usize> {
    (0..bytes.len().min(LOOK))
        .find(|&at| bytes[at..].starts_with(b"SAH") && Sah::parse(&bytes[at..]).is_ok())
}

/// What makes `bytes` look structured, if anything does.
fn structure(bytes: &[u8], sah: bool) -> Option<String> {
    if sah && let Some(at) = index_at(bytes) {
        return Some(format!("an index parses at offset {at}"));
    }
    if let Some((name, 0)) = magic(bytes) {
        return Some(format!("a {name} stream starts it"));
    }
    let e = entropy(bytes);
    (e < LOW_ENTROPY && !bytes.is_empty()).then(|| format!("low entropy ({e:.1} bits a byte)"))
}

/// The JSON of layer `i` of `doc`.
fn layer_json(doc: &RecipeDoc, i: usize) -> Value {
    serde_json::to_value(&doc.layers[i]).unwrap_or(Value::Null)
}

/// RFC 6902 add, remove and replace of object members and array elements (all a hint's patch uses); false when a
/// path does not lead anywhere.
fn apply_simple(doc: &mut Value, patch: &Value) -> bool {
    let Some(ops) = patch.as_array() else {
        return false;
    };
    for op in ops {
        let (Some(path), Some(kind)) = (op["path"].as_str(), op["op"].as_str()) else {
            return false;
        };
        let Some((parent, last)) = path.rsplit_once('/') else {
            return false;
        };
        let Some(target) = doc.pointer_mut(parent) else {
            return false;
        };
        match (kind, target) {
            ("remove", Value::Object(o)) => {
                o.remove(last);
            }
            ("add" | "replace", Value::Object(o)) => {
                o.insert(last.into(), op["value"].clone());
            }
            ("add", Value::Array(a)) => match last.parse::<usize>() {
                Ok(n) if n <= a.len() => a.insert(n, op["value"].clone()),
                _ => return false,
            },
            ("replace", Value::Array(a)) => {
                match last.parse::<usize>().ok().and_then(|n| a.get_mut(n)) {
                    Some(v) => *v = op["value"].clone(),
                    None => return false,
                }
            }
            _ => return false,
        }
    }
    true
}

fn codec_layer(name: &str) -> Value {
    json!({"kind": "codec", "codec": {"codec": name}})
}

impl RecipeDoc {
    /// Why this recipe does not open `file` (or does, with nothing to say): see the module's text.
    pub fn near_miss(&self, file: &[u8], ctx: &Context) -> NearMiss {
        let sah = self.target == Target::Sah;
        let mut out = NearMiss {
            opened: false,
            layers: self.trace(file, ctx),
            failing: None,
            last_structured: None,
            hints: Vec::new(),
        };
        let mut last_out: Option<(usize, Vec<u8>, bool)> = None;
        let mut failed = None;
        self.walk(file, ctx, &mut |s: TraceStep<'_>| match s.output {
            Ok(next) => {
                if let Some(why) = structure(next, sah) {
                    out.last_structured = Some(Structured {
                        layer: s.index + 1,
                        why,
                    });
                }
                let head = &next[..next.len().min(LOOK)];
                last_out = Some((s.index, next.to_vec(), !(s.shows_key)(head)));
            }
            Err(why) => {
                // The layer ran alone, as layer 1: its number said again.
                let rest = why.strip_prefix("layer 1").unwrap_or(why);
                out.failing = Some(Failing {
                    layer: s.index + 1,
                    kind_words: s.layer.words(),
                    reason: format!("layer {}{rest}", s.index + 1),
                });
                failed = Some((s.index, why.to_string(), s.input.to_vec()));
            }
        });
        if let Some((i, why, input)) = failed {
            out.hints
                .extend(self.failure_hints(i, &why, &input, file, ctx));
        }
        if out.failing.is_none() {
            let (i, bytes, key_free) = last_out.unwrap_or((0, Vec::new(), true));
            let hints = self.end_hints(i, &bytes, sah, key_free);
            out.opened = hints.is_empty() && !self.layers.is_empty();
            out.hints.extend(hints);
        }
        out
    }

    /// Whether layer `i` opens `file` once `patch` is applied to the recipe.
    fn opens_with(&self, i: usize, patch: &Value, file: &[u8], ctx: &Context) -> bool {
        let Ok(mut v) = serde_json::to_value(self) else {
            return false;
        };
        if !apply_simple(&mut v, patch) {
            return false;
        }
        let Ok(doc) = RecipeDoc::from_json(v.to_string().as_bytes()) else {
            return false;
        };
        let mut opened = false;
        doc.walk(file, ctx, &mut |s| {
            opened |= s.index == i && s.output.is_ok()
        });
        opened
    }

    /// Hints for layer `i` failing with `why` on `input`.
    fn failure_hints(
        &self,
        i: usize,
        why: &str,
        input: &[u8],
        file: &[u8],
        ctx: &Context,
    ) -> Vec<Hint> {
        let layer = layer_json(self, i);
        let kind = layer["kind"].as_str().unwrap_or("");
        let mode = layer["recipe"]["mode"].as_str().unwrap_or("");
        let mut hints = Vec::new();
        let at = format!("/layers/{i}");
        let padded = matches!(mode, "ecb" | "cbc" | "pcbc")
            && (layer["recipe"]["padded"] == json!(true)
                || layer["recipe"]["padding"]
                    .as_str()
                    .is_some_and(|p| p != "none"));
        if kind == "cipher" && padded {
            let mut patch =
                vec![json!({"op": "add", "path": format!("{at}/recipe/padding"), "value": "none"})];
            if layer["recipe"].get("padded").is_some() {
                patch.insert(
                    0,
                    json!({"op": "remove", "path": format!("{at}/recipe/padded")}),
                );
            }
            let patch = Value::Array(patch);
            // Only when the layer opens without its padding check was the padding what failed.
            if self.opens_with(i, &patch, file, ctx) {
                hints.push(Hint {
                    kind: "padding",
                    message: format!(
                        "a padding error on the last block of layer {}: the mode or IV is likely wrong (the patch \
                         opens it without padding, to show its bytes)",
                        i + 1
                    ),
                    suggested_patch: Some(patch),
                });
            }
        }
        let aead = matches!(mode, "gcm" | "ccm" | "eax" | "ocb" | "siv" | "gcmSiv")
            || layer["recipe"]["stream"]["kind"]
                .as_str()
                .is_some_and(|k| k.contains("Poly1305"));
        if why.contains("tag") || (kind == "cipher" && aead && why.contains("does not decrypt")) {
            hints.push(Hint {
                kind: "tag",
                message: format!(
                    "the tag of layer {} does not check: the key, the nonce or the additional data is wrong, or the \
                     tag lies elsewhere",
                    i + 1
                ),
                suggested_patch: None,
            });
        }
        if kind == "codec" {
            match magic(input) {
                Some((name, k @ (2 | 4 | 8))) => hints.push(Hint {
                    kind: "lengthPrefix",
                    message: format!(
                        "a valid {name} header at offset {k} of the bytes layer {} is given suggests a {k}-byte \
                         length prefix",
                        i + 1
                    ),
                    suggested_patch: Some(json!([
                        {"op": "replace", "path": format!("{at}/codec"), "value": {"codec": name}},
                        {"op": "add", "path": format!("{at}/size"), "value": {"width": k}},
                    ])),
                }),
                Some((name, 0)) => hints.push(Hint {
                    kind: "otherCodec",
                    message: format!("the bytes layer {} is given start as a {name} stream", i + 1),
                    suggested_patch: Some(json!([
                        {"op": "replace", "path": format!("{at}/codec"), "value": {"codec": name}},
                    ])),
                }),
                Some((name, k)) => hints.push(Hint {
                    kind: "codecOffset",
                    message: format!(
                        "a {name} stream starts at offset {k} of the bytes layer {} is given: {k} bytes lie before it",
                        i + 1
                    ),
                    suggested_patch: None,
                }),
                None if entropy(input) > HIGH_ENTROPY => hints.push(Hint {
                    kind: "notDecrypted",
                    message: format!(
                        "the bytes layer {} is given still look random: an earlier layer, its key or its IV is wrong",
                        i + 1
                    ),
                    suggested_patch: None,
                }),
                None => {}
            }
        }
        hints
    }

    /// Hints for what the last layer (`i`) made, every layer having opened. `key_free`: its first bytes show no key,
    /// so a patch may hold some of them.
    fn end_hints(&self, i: usize, bytes: &[u8], sah: bool, key_free: bool) -> Vec<Hint> {
        let mut hints = Vec::new();
        let n = i + 1;
        if let Some((name, 0)) = magic(bytes) {
            hints.push(Hint {
                kind: "missingCodec",
                message: format!("the bytes after layer {n} are a {name} stream: a codec layer may be missing"),
                suggested_patch: Some(json!([{"op": "add", "path": format!("/layers/{n}"), "value": codec_layer(name)}])),
            });
            return hints;
        }
        if !sah {
            return hints;
        }
        if Sah::parse(bytes).is_ok() {
            return hints;
        }
        let e = entropy(bytes);
        match index_at(bytes) {
            Some(k) => {
                let layer = layer_json(self, i);
                let header = layer["recipe"]["header"].as_u64();
                // A frame that checks the k bytes before the index and writes them back.
                let patch = key_free.then(|| {
                    json!([{"op": "add", "path": format!("/layers/{n}"), "value": {
                        "kind": "frame", "head": [{"field": "magic", "hex": hex::encode(&bytes[..k])}]
                    }}])
                });
                let more = header.map_or(String::new(), |h| {
                    format!("; the header length may be {} not {h}", h + k as u64)
                });
                hints.push(Hint {
                    kind: "headerLength",
                    message: format!(
                        "the output after layer {n} is low-entropy but the index does not parse at offset 0; it \
                         parses at offset {k}{more} (the patch keeps the {k} bytes before it as a frame)"
                    ),
                    suggested_patch: patch,
                });
            }
            None if e > HIGH_ENTROPY => hints.push(Hint {
                kind: "stillEncrypted",
                message: format!(
                    "the bytes after layer {n} still look random ({e:.1} bits a byte): a layer is missing, or the key \
                     or IV is wrong"
                ),
                suggested_patch: None,
            }),
            None => hints.push(Hint {
                kind: "notAnIndex",
                message: format!(
                    "the bytes after layer {n} are not an index{}",
                    if e < LOW_ENTROPY { " though they look structured" } else { "" }
                ),
                suggested_patch: None,
            }),
        }
        hints
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use zeroize::Zeroizing;

    use super::*;
    use crate::sah::build;

    fn doc(layers: &str) -> RecipeDoc {
        RecipeDoc::from_json(
            format!(r#"{{"format":"sah-recipe","version":1,"roles":[{{"name":"key"}}],"layers":[{layers}]}}"#).as_bytes(),
        )
        .unwrap()
    }

    fn patched(d: &RecipeDoc, patch: &Value) -> RecipeDoc {
        let mut v = serde_json::to_value(d).unwrap();
        assert!(apply_simple(&mut v, patch));
        RecipeDoc::from_json(v.to_string().as_bytes()).unwrap()
    }

    fn index() -> Vec<u8> {
        let files: Vec<(Vec<u8>, u64)> = (0..20)
            .map(|i| (format!("data\\f{i}.txt").into_bytes(), 10))
            .collect();
        build::of_files(&files, false).unwrap().to_bytes().unwrap()
    }

    type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

    fn roles() -> Roles {
        vec![("key".into(), Zeroizing::new((1..=16u8).collect()))]
    }

    fn compress(bytes: &[u8]) -> Vec<u8> {
        studio_crypt::codec::encode(&studio_crypt::codec::Codec::Zlib { level: None }, bytes)
            .unwrap()
    }

    /// A header 3 bytes short: the index parses at offset 3, and the hint's patch opens it.
    #[test]
    fn a_short_header_is_found_and_its_patch_opens_the_file() {
        let r = roles();
        let c = Context::new(&r, "data.sah");
        let plain = index();
        let ctr = r#"{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}}"#;
        let right = doc(ctr);
        let sealed = right
            .encrypt(
                &[b"xyz".as_slice(), &plain].concat(),
                &c,
                &right
                    .layers
                    .iter()
                    .map(super::super::layers::fresh)
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let m = right.near_miss(&sealed, &c);
        assert!(!m.opened);
        let hint = m.hints.iter().find(|h| h.kind == "headerLength").unwrap();
        assert!(
            hint.message.contains("offset 3") && hint.message.contains("19 not 16"),
            "{}",
            hint.message
        );
        assert_eq!(m.last_structured.as_ref().unwrap().layer, 1);
        let fixed = patched(&right, hint.suggested_patch.as_ref().unwrap());
        assert_eq!(fixed.decrypt(&sealed, &c).unwrap().plain.to_vec(), plain);
        assert!(fixed.near_miss(&sealed, &c).opened);
    }

    /// A zlib stream after a 4-byte length: the codec fails, and the hint's patch opens it.
    #[test]
    fn a_length_prefix_before_a_codec_is_hinted_and_patched() {
        let r = roles();
        let c = Context::new(&r, "data.sah");
        let plain = index();
        let file = [
            (plain.len() as u32).to_le_bytes().as_slice(),
            &compress(&plain),
        ]
        .concat();
        let d = doc(r#"{"kind":"codec","codec":"zlib"}"#);
        let m = d.near_miss(&file, &c);
        let f = m.failing.as_ref().unwrap();
        assert_eq!(f.layer, 1);
        let hint = m.hints.iter().find(|h| h.kind == "lengthPrefix").unwrap();
        assert!(hint.message.contains("offset 4"), "{}", hint.message);
        let fixed = patched(&d, hint.suggested_patch.as_ref().unwrap());
        assert!(fixed.near_miss(&file, &c).opened);
        assert_eq!(fixed.decrypt(&file, &c).unwrap().plain.to_vec(), plain);
    }

    /// A codec left out: the bytes after the last layer are a zlib stream, and the patch adds the codec.
    #[test]
    fn a_missing_codec_is_hinted_and_patched() {
        let r = roles();
        let c = Context::new(&r, "data.sah");
        let plain = index();
        let file: Vec<u8> = compress(&plain).iter().map(|b| b ^ 0x5a).collect();
        let d = doc(r#"{"kind":"xor","with":{"from":"hex","hex":"5a"}}"#);
        let m = d.near_miss(&file, &c);
        assert!(!m.opened && m.failing.is_none());
        let hint = m.hints.iter().find(|h| h.kind == "missingCodec").unwrap();
        let fixed = patched(&d, hint.suggested_patch.as_ref().unwrap());
        assert_eq!(fixed.decrypt(&file, &c).unwrap().plain.to_vec(), plain);
        assert!(fixed.near_miss(&file, &c).opened);
    }

    /// A wrong key: the bytes still look random after the cipher; a padding failure says so, with a patch that opens
    /// the layer to show its bytes; no hint quotes a byte of the key.
    #[test]
    fn wrong_keys_and_padding_are_said_without_key_bytes() {
        let r = roles();
        let c = Context::new(&r, "data.sah");
        let plain = index();
        let cbc = r#"{"kind":"cipher","recipe":{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true}}"#;
        let d = doc(cbc);
        let fresh: Vec<_> = d.layers.iter().map(super::super::layers::fresh).collect();
        let sealed = d.encrypt(&plain, &c, &fresh).unwrap();
        assert!(d.near_miss(&sealed, &c).opened);
        let other = vec![("key".to_string(), Zeroizing::new(vec![9u8; 16]))];
        let wrong = Context::new(&other, "data.sah");
        let m = d.near_miss(&sealed, &wrong);
        let text = serde_json::to_string(&m).unwrap();
        assert!(!text.contains(&hex::encode([9u8; 16])));
        match &m.failing {
            Some(f) => {
                assert!(f.reason.starts_with("layer 1: "), "{}", f.reason);
                let hint = m.hints.iter().find(|h| h.kind == "padding").unwrap();
                let fixed = patched(&d, hint.suggested_patch.as_ref().unwrap());
                assert!(fixed.near_miss(&sealed, &wrong).failing.is_none());
            }
            // The last block happened to unpad: the bytes are random.
            None => assert!(m.hints.iter().any(|h| h.kind == "stillEncrypted")),
        }
    }
}
