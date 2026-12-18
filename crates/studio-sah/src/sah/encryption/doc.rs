//! A recipe file: how a file becomes its plain bytes, as an ordered list of layers, the outermost first ([`Layer`]):
//! ciphers, codecs, byte work, text armor, shuffles, layers over parts of the bytes, groups and sandboxed scripts.
//! Keys come from the key files bound to the recipe's roles through key steps ([`KeyStep`]). Written back, the layers
//! are applied again in reverse; a layer that cannot be (a script with no `encode`) makes the file read only, and
//! [`RecipeDoc::read_only_reason`] names it. Every open says how it was verified ([`Verification`]).
//!
//! The file is versioned JSON (`"format": "sah-recipe", "version": 1`, its JSON Schema `docs/sah-recipe.schema.json`);
//! secrets never appear in it, only the names of the roles they fill. Its literal bytes (`text` and `hex` byte sources,
//! bytewise seeds, params) are exported in clear with it: they hold public format constants only, never a secret, and
//! keys reach it only through roles ([`RecipeDoc::notes`] flags a long literal used as a key's input). Everything in it is checked before use
//! ([`RecipeDoc::from_json`]): its size, its fields (no unknown one), and every count, offset, length, round count and
//! memory cost against a bound. Its only access to files is to the bytes of the file being opened and to the key files
//! bound to its roles.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use studio_crypt::keytext::KeyForm;
use zeroize::Zeroizing;

use super::defaults::is_default;
use super::layers::{self, Ranges};
pub use super::layers::{CodecName, CodecSpec, Combine, Field, Gen, Layer, Order, Scheme};
use super::recipe::{Iv, MAX_CHUNK, MAX_OFFSET, Pos};
use super::schema as mirror;
use super::script_layer;
use super::steps::{self, Cost, Names, Run};
pub use super::steps::{Bytes, KeyStep, NameCase, NameOf, UnwrapAlgo};

/// How a role's key file holds its secret (the older names `text`, `bytes`/`raw`, `hex`, `base64`, `pem` and `0x`
/// still read).
pub type RoleForm = KeyForm;

/// What the format field holds, and the version this reader writes and reads.
pub const FORMAT: &str = "sah-recipe";
pub const VERSION: u32 = 1;

/// Bounds on a recipe file: its size, and what it may hold.
pub const MAX_FILE: usize = 1 << 20;
const MAX_LAYERS: usize = 8;
const MAX_ALL_LAYERS: usize = 32;
const MAX_NESTING: usize = 4;
const MAX_ROLES: usize = 8;
const MAX_PARAMS: usize = 16;
const MAX_TEXT: usize = 4096;
const MAX_SCRIPT: usize = 64 << 10;
const MAX_RANGES: usize = 16;
/// A literal this long or longer used as a key's input looks like a secret kept in the recipe ([`RecipeDoc::notes`]).
const SECRET_LIKE: usize = 8;
/// The most bytes key steps hold at once (an RSA private key's DER, a JSON key file).
pub const MAX_KEY_BYTES: usize = 16 << 10;
/// The most bytes a role's key file holds: one larger than a key is read in parts only (a key inside a program's
/// file, a key table of a row an entry).
pub const MAX_KEY_FILE: usize = 16 << 20;
/// The most bytes a layer may produce (an index is at most this, [`crate::sah::MAX_INDEX_BYTES`]).
pub const MAX_OUTPUT: usize = 32 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RecipeDoc {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// The secrets it takes, by name: a key file is bound to each when it is used. `key` when none are named.
    #[serde(default)]
    pub roles: Vec<Role>,
    /// Named texts its steps read (a `param` source).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// What it opens: a data.sah (the default), a whole data.saf, or each entry of a data.saf by itself.
    #[serde(default, skip_serializing_if = "is_default")]
    pub target: Target,
    /// How what it opens is known to be right.
    #[serde(default, skip_serializing_if = "is_default")]
    pub verify: Verify,
    /// A check that the bound key files are the ones the file was sealed with, made before any layer is tried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<Fingerprint>,
    pub layers: Vec<Layer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    /// The data.sah index.
    #[default]
    Sah,
    /// The whole data.saf, its entries read at their offsets in it.
    Saf,
    /// Each entry of the data.saf by itself, its stored bytes only (the entry's name, path, offset, size and number
    /// may go into its key).
    Entry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Verify {
    /// What it opens must read as what it is: a data.sah index parses, an entry's or data.saf's bytes are taken as
    /// they come.
    #[default]
    Parse,
    /// A tag of a cipher layer must check it (an index must still parse).
    Tag,
    /// Nothing checks it: what opens is shown as unverified.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ScriptLang {
    #[default]
    Rhai,
    Wasm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Role {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// How its key file's bytes read (as text unless said: its line breaks and surrounding spaces trimmed).
    #[serde(default = "text_form", deserialize_with = "role_form")]
    #[schemars(with = "mirror::KeyFormIn")]
    pub form: RoleForm,
}

fn text_form() -> KeyForm {
    KeyForm::Text
}

/// A role's form: `studio_crypt`'s, or an older recipe's name for one.
fn role_form<'de, D: Deserializer<'de>>(d: D) -> Result<KeyForm, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum In {
        Old(String),
        New(KeyForm),
    }
    Ok(match In::deserialize(d)? {
        // Code pages by their Windows names too (`cp949`, the Korean clients'; `utf8`).
        In::New(KeyForm::Password {
            encoding: studio_crypt::keytext::TextEncoding::CodePage(label),
        }) => KeyForm::Password {
            encoding: match label.to_ascii_lowercase().as_str() {
                "utf8" | "utf-8" | "cp65001" => studio_crypt::keytext::TextEncoding::Utf8,
                "cp949" | "uhc" => studio_crypt::keytext::TextEncoding::CodePage("euc-kr".into()),
                _ => studio_crypt::keytext::TextEncoding::CodePage(label),
            },
        },
        In::New(f) => f,
        In::Old(s) => match s.as_str() {
            "password" => KeyForm::Password {
                encoding: studio_crypt::keytext::TextEncoding::Utf8,
            },
            "text" => KeyForm::Text,
            "bytes" | "raw" => KeyForm::Raw,
            "hex" => KeyForm::Hex,
            "base64" => KeyForm::Base64,
            "pem" => KeyForm::Pem,
            "0x" => KeyForm::ZeroXList,
            _ => return Err(serde::de::Error::custom("not a role form")),
        },
    })
}

/// A named text the steps read: shown with the recipe, changed without touching its layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Param {
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub value: String,
}

/// At most 40 characters of a name, for a note.
fn cut_name(name: &str) -> String {
    name.chars().take(40).collect()
}

/// What a recipe runs with: the bytes bound to each role, and the name and path (within the client) of the file it
/// opens.
pub struct Context<'a> {
    pub roles: &'a [(String, Zeroizing<Vec<u8>>)],
    pub name: &'a str,
    pub path: &'a str,
    /// Whether the recipe's owner turned its scripts on: off, a script layer refuses to run.
    pub scripts: bool,
    /// Whether the recipe's owner allowed it to save though it combines a key with the data directly
    /// ([`RecipeDoc::exposes_keys`]): off, such a recipe opens read only.
    pub key_writes: bool,
    /// The data.saf entry a per-entry recipe opens ([`Target::Entry`]): none for any other file.
    pub entry: Option<EntryInfo<'a>>,
    /// Where the key bytes of step lists that do not depend on the entry are kept between its entries; none, each
    /// open makes them anew. Only one recipe's runs may share one.
    pub keys: Option<&'a super::KeyCache>,
    /// The client's data.sah as stored, for a recipe of its data.saf or its entries ([`Bytes::Index`]).
    pub index: Option<&'a [u8]>,
    /// An explicit read of an entry of an archive already open: a codec stream cut short gives the bytes it decoded
    /// before its end, labelled ([`PLAIN_SIZE_UNCONFIRMED`]). Never while a key or recipe is still being tried.
    pub salvage: bool,
}

/// A data.saf entry as its index names it, for the steps that read it ([`super::steps::Bytes::EntryName`] and on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryInfo<'a> {
    /// Its name as stored, in the client's code page.
    pub name: &'a [u8],
    /// Its full path as stored ([`crate::sah::Sah::files`]).
    pub path: &'a [u8],
    pub offset: u64,
    /// Its size as the index gives it: the bytes data.saf stores.
    pub size: u64,
    /// Its number among the index's files, from 0.
    pub index: u64,
    /// The index's 32-bit field after its size (its time), when the caller knows it.
    pub time: Option<u64>,
    /// How many bytes of `path` are the root folder's name and its separator (0 when the root has none).
    pub root: usize,
}

impl<'a> Context<'a> {
    /// The context of a file at the client's top, its path its name.
    pub fn new(roles: &'a [(String, Zeroizing<Vec<u8>>)], name: &'a str) -> Self {
        Self {
            roles,
            name,
            path: name,
            scripts: false,
            key_writes: false,
            entry: None,
            keys: None,
            index: None,
            salvage: false,
        }
    }

    /// This context, of the data.saf entry `entry`.
    pub fn with_entry(self, entry: EntryInfo<'a>) -> Self {
        Self {
            entry: Some(entry),
            ..self
        }
    }

    /// This context, its recipe's key-exposing writes allowed or not ([`Self::key_writes`]).
    pub fn with_key_writes(self, on: bool) -> Self {
        Self {
            key_writes: on,
            ..self
        }
    }
}

/// Why a recipe that combines its key with the data directly does not save, unless its owner allows it.
pub const KEY_WRITES: &str = "this recipe writes data combined directly with its key (a weak format: anyone who knows part of the content can recover the key); allow key writes for this recipe to save";

/// What a save with key writes allowed says when its recipe wrote data combined directly with its key.
pub const KEY_WRITES_SAVED: &str = "saved with key writes allowed: this recipe writes data combined directly with its key (a weak format: anyone who knows part of the content can recover the key)";

/// A save's bytes, and what its owner should be told of them ([`KEY_WRITES_SAVED`]).
#[derive(Clone, PartialEq, Eq)]
pub struct Saved {
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

/// What a layer kept from reading, to write the file back as it was.
#[derive(Clone, PartialEq, Eq)]
pub enum Kept {
    /// A xor or bytewise layer's key as read from the file, written back with it; why it cannot be, when its key lies in
    /// the bytes the layer changes.
    Key {
        key: Zeroizing<Vec<u8>>,
        read_only: Option<String>,
    },
    /// A cipher layer's header and trailer.
    Cipher {
        head: Vec<u8>,
        tail: Vec<u8>,
    },
    /// A shuffle's table, when it had one.
    Shuffle(Option<Vec<u32>>),
    /// A group's layers'.
    Inner(Vec<Kept>),
    /// A partial layer's, for each of its runs.
    Runs(Vec<Vec<Kept>>),
    /// A script layer's bytes as they were stored, for its `encode` to read.
    Stored(Zeroizing<Vec<u8>>),
    /// A codec layer whose stream ended before its bytes did: why its plain size is not confirmed
    /// ([`PLAIN_SIZE_UNCONFIRMED`]).
    Unconfirmed(String),
    None,
}

/// The label of a file whose plain size its bytes do not confirm (a codec stream with bytes after its end): it reads
/// as its stream decodes, and no save rewrites or moves it.
pub const PLAIN_SIZE_UNCONFIRMED: &str = "plain size not confirmed";

/// Never a key's bytes.
impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Key { key, read_only } => write!(f, "Key({} bytes, {read_only:?})", key.len()),
            Self::Cipher { head, tail } => write!(f, "Cipher({head:?}, {tail:?})"),
            Self::Shuffle(t) => write!(f, "Shuffle({t:?})"),
            Self::Inner(k) => write!(f, "Inner({k:?})"),
            Self::Runs(r) => write!(f, "Runs({r:?})"),
            Self::Unconfirmed(why) => write!(f, "Unconfirmed({why})"),
            Self::Stored(b) => write!(f, "Stored({} bytes)", b.len()),
            Self::None => write!(f, "None"),
        }
    }
}

impl Kept {
    /// Why what was read cannot be written back, if it cannot (a key read from the bytes its layer changes).
    pub fn read_only_reason(kept: &[Kept]) -> Option<String> {
        kept.iter().find_map(|k| match k {
            Self::Key { read_only, .. } => read_only.clone(),
            Self::Inner(inner) => Self::read_only_reason(inner),
            Self::Runs(runs) => runs.iter().find_map(|r| Self::read_only_reason(r)),
            Self::Unconfirmed(why) => Some(why.clone()),
            _ => None,
        })
    }

    /// Why the plain size of what was opened is not confirmed ([`PLAIN_SIZE_UNCONFIRMED`]), when a layer says so.
    pub fn unconfirmed(kept: &[Kept]) -> Option<String> {
        kept.iter().find_map(|k| match k {
            Self::Unconfirmed(why) => Some(why.clone()),
            Self::Inner(inner) => Self::unconfirmed(inner),
            Self::Runs(runs) => runs.iter().find_map(|r| Self::unconfirmed(r)),
            _ => None,
        })
    }
}

/// A file opened under a recipe: its plain bytes, what each layer kept, and how it was verified.
pub struct Opened {
    pub plain: Zeroizing<Vec<u8>>,
    pub kept: Vec<Kept>,
    pub verification: Verification,
    /// Why this file cannot be written back, beyond its recipe's own reason ([`RecipeDoc::read_only_reason`]): a key
    /// read from bytes its layer changes, a tag the recipe says checks it that did not.
    pub read_only: Option<String>,
    /// Whether its key check, as the recipe states it, shows a key the open made: the format publishes that key, so
    /// it is key-exposing ([`KEY_WRITES`]) and saves only with key writes allowed.
    pub publishes_key: bool,
}

/// Never the plain bytes: their length and the label only.
impl std::fmt::Debug for Opened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Opened({} bytes, {:?})",
            self.plain.len(),
            self.verification
        )
    }
}

impl RecipeDoc {
    /// A recipe file of one cipher layer.
    pub fn single(recipe: super::Recipe) -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            name: String::new(),
            about: String::new(),
            roles: Vec::new(),
            params: Vec::new(),
            target: Target::Sah,
            verify: Verify::Parse,
            fingerprint: None,
            layers: vec![Layer::Cipher {
                recipe,
                key: Vec::new(),
                iv: Vec::new(),
                sbox: Vec::new(),
            }],
        }
    }

    /// The recipe in `text`, checked; why not, in words that never quote it at length.
    pub fn from_json(text: &[u8]) -> std::result::Result<Self, String> {
        if text.len() > MAX_FILE {
            return Err(format!("a recipe file is at most {MAX_FILE} bytes"));
        }
        let doc: Self = serde_json::from_slice(text).map_err(|e| {
            let mut why = e.to_string();
            cut(&mut why, 160);
            format!("not a recipe file: {why}")
        })?;
        doc.check()?;
        Ok(doc)
    }

    pub fn to_json(&self) -> std::result::Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|_| "the recipe could not be written as JSON".to_string())
    }

    /// Whether a cipher layer writes the same nonce or IV with every save (one fixed by its format or derived from the
    /// key, as the client reads it): kept as it is, but it weakens the encryption, and the app says so.
    pub fn reuses_nonce(&self) -> bool {
        fn any(layers: &[Layer]) -> bool {
            layers.iter().any(|l| match l {
                Layer::Cipher { recipe, .. } => recipe.reuses_nonce(),
                Layer::Partial { layers, .. }
                | Layer::Group { layers }
                | Layer::MinSize { layers, .. } => any(layers),
                _ => false,
            })
        }
        any(&self.layers)
    }

    /// Notes for its owner on importing it, none an error: a literal of [`SECRET_LIKE`] bytes or more fed into a key
    /// (a secret kept in the recipe is exported in clear with it; keys belong in roles).
    pub fn notes(&self) -> Vec<String> {
        self.notes_from(SECRET_LIKE)
    }

    /// [`Self::notes`] for exporting it: a key or an xor pattern made from a literal of any length is named, for a
    /// short one may still be key or keystream bytes a search recovered (the notes of import keep [`SECRET_LIKE`]).
    pub fn export_notes(&self) -> Vec<String> {
        self.notes_from(1)
    }

    /// The notes, a literal fed into a key or an xor noted from `min` bytes.
    fn notes_from(&self, min: usize) -> Vec<String> {
        let at_least = |b: &Bytes, min: usize| match b {
            Bytes::Text { text } => text.len() >= min,
            Bytes::Hex { hex } => hex.len() / 2 >= min,
            _ => false,
        };
        let long = |b: &Bytes| at_least(b, SECRET_LIKE);
        let sized = if min > 1 {
            format!(" of {min} bytes or more")
        } else {
            String::new()
        };
        let clear =
            "is exported in clear with the recipe; if it is a secret, bind it to a role instead";
        let mut notes = Vec::new();
        if self.exposes_keys() {
            notes.push(format!("Warning: {KEY_WRITES}"));
        }
        layers::each_key_steps(&self.layers, &mut |at, steps| {
            let mut any = false;
            steps::each_bytes(steps, &mut |b| any |= at_least(b, min));
            if any {
                notes.push(format!(
                    "layer {at}: a key is made from a literal{sized}, which {clear}"
                ));
            }
        });
        layers::each_xor(&self.layers, &mut |at, with| {
            if at_least(with, min) {
                notes.push(format!(
                    "layer {at}: its xor pattern is a literal{sized}, which {clear}"
                ));
            }
        });
        for p in &self.params {
            if p.value.len() >= SECRET_LIKE {
                notes.push(format!(
                    "param {:?}: its value of {SECRET_LIKE} bytes or more {clear}",
                    cut_name(&p.name)
                ));
            }
        }
        if let Some(f) = &self.fingerprint {
            let mut any = long(&f.message);
            steps::each_bytes(&f.key, &mut |b| any |= long(b));
            if any {
                notes.push(format!(
                    "its key check is made from a literal of {SECRET_LIKE} bytes or more, which {clear}"
                ));
            }
            // Any key form may hold a weak key; only a slow derivation keeps the check from testing guesses fast.
            let slow = f.key.iter().any(|s| {
                matches!(
                    s,
                    KeyStep::Pbkdf1 { .. }
                        | KeyStep::Pbkdf2 { .. }
                        | KeyStep::Scrypt { .. }
                        | KeyStep::Bcrypt { .. }
                        | KeyStep::BcryptPbkdf { .. }
                        | KeyStep::Argon2 { .. }
                        | KeyStep::Evp { .. }
                )
            });
            if !slow {
                notes.push(
                    "This format's key id makes passwords quicker to guess: it is computed from the key with no slow key derivation in between, so each guess at a weak key is checked at once"
                        .into(),
                );
            }
        }
        notes
    }

    /// Whether it combines a role's key bytes with the data directly ([`layers::exposes_keys`]): it opens, and saves
    /// only when its owner allows key writes ([`Context::with_key_writes`]).
    pub fn exposes_keys(&self) -> bool {
        layers::exposes_keys(&self.layers) || self.check_publishes_key()
    }

    /// The roles each script layer is given (by the layer's name, `2` or `1.3`): the only key bytes it sees, for the
    /// owner to read before turning scripts on.
    pub fn script_roles(&self) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        layers::each_script(&self.layers, &mut |at, roles| {
            out.push((at.to_string(), roles.to_vec()));
        });
        out
    }

    /// The role names it takes.
    pub fn role_names(&self) -> Vec<String> {
        if self.roles.is_empty() {
            vec!["key".into()]
        } else {
            self.roles.iter().map(|r| r.name.clone()).collect()
        }
    }

    /// Whether every layer can be applied again.
    pub fn writable(&self) -> bool {
        self.read_only_reason().is_none()
    }

    /// Why it cannot be written back, naming the layer, if it cannot.
    pub fn read_only_reason(&self) -> Option<String> {
        if let Some(why) = self.fingerprint_reason() {
            return Some(why);
        }
        let layer = self
            .layers
            .iter()
            .enumerate()
            .find_map(|(i, l)| l.read_only_reason(&(i + 1).to_string()));
        layer.or_else(|| {
            (self.verify == Verify::Tag && !self.layers.iter().any(Layer::tags_all)).then(|| {
                "its recipe says a tag verifies all of it, and no tagged layer covers all of it: it opens read only"
                    .into()
            })
        })
    }

    /// Why its key check could not be written back where it lies, if it could not: in bytes its first layer changes
    /// (the data), over a field, or in bytes a tag or HMAC covers.
    fn fingerprint_reason(&self) -> Option<String> {
        let f = self.fingerprint.as_ref()?;
        let why = match self.layers.first() {
            Some(Layer::Cipher { recipe, .. }) => recipe.fingerprint_reason(f.at, f.len),
            Some(Layer::Partial {
                ranges: Ranges::From { pos },
                ..
            }) if !pos.from_end && !f.at.from_end && f.at.at.saturating_add(f.len) <= pos.at => {
                None
            }
            _ => Some("its key check lies in bytes its first layer changes".into()),
        };
        why.map(|w| format!("{w}, so a save could not write it: it opens read only"))
    }

    pub fn check(&self) -> std::result::Result<(), String> {
        if self.format != FORMAT || self.version != VERSION {
            return Err(format!("a recipe file is {FORMAT} version {VERSION}"));
        }
        text_ok(&self.name, "its name")?;
        text_ok(&self.about, "its description")?;
        if self.roles.len() > MAX_ROLES || self.params.len() > MAX_PARAMS {
            return Err(format!(
                "a recipe has at most {MAX_ROLES} roles and {MAX_PARAMS} params"
            ));
        }
        let roles = self.role_names();
        for (i, r) in self.roles.iter().enumerate() {
            text_ok(&r.name, "a role's name")?;
            text_ok(&r.about, "a role's description")?;
            if r.name.is_empty() || roles[..i].contains(&r.name) {
                return Err("each role has a name of its own".into());
            }
        }
        for (i, p) in self.params.iter().enumerate() {
            for t in [&p.name, &p.about, &p.value] {
                text_ok(t, "a param")?;
            }
            if p.name.is_empty() || self.params[..i].iter().any(|q| q.name == p.name) {
                return Err("each param has a name of its own".into());
            }
        }
        let names = Names {
            roles: &roles,
            params: &self.params,
        };
        if let Some(f) = &self.fingerprint {
            if !roles.contains(&f.role) {
                return Err("a fingerprint is keyed by one of the recipe's roles".into());
            }
            steps::bytes_ok(&f.message, &names)?;
            steps::steps_ok(&f.key, &names, &mut Cost::default(), 0)?;
            let most = studio_crypt::hash::output_len(f.hash.parts().1);
            if !(1..=most).contains(&f.len) || f.at.at > MAX_OFFSET {
                return Err(format!(
                    "a key check is 1 to {most} bytes within {MAX_OFFSET} of an end"
                ));
            }
        }
        let mut cost = Cost::default();
        let mut all = 0;
        layers_ok(&self.layers, &names, &mut cost, &mut all, 0)?;
        if self.target == Target::Saf {
            if self.fingerprint.is_some() {
                return Err("a recipe for a whole data.saf has no key check".into());
            }
            super::saf::levels_ok(&self.layers)?;
        }
        if self.target != Target::Entry && self.reads_entry() {
            return Err(
                "bytes of a data.saf entry are read only by a recipe for its entries".into(),
            );
        }
        Ok(())
    }

    /// Whether a step reads a data.saf entry's name, path, offset, size or number.
    fn reads_entry(&self) -> bool {
        let entry = |b: &steps::Bytes| {
            matches!(
                b,
                steps::Bytes::EntryName { .. }
                    | Bytes::EntryPath { .. }
                    | Bytes::EntryOffset { .. }
                    | Bytes::EntrySize { .. }
                    | Bytes::EntryIndex { .. }
                    | Bytes::EntryTime { .. }
                    | Bytes::RoleRow { .. }
            )
        };
        let mut any = false;
        layers::each_key_steps(&self.layers, &mut |_, steps| {
            steps::each_bytes(steps, &mut |b| any |= entry(b));
        });
        layers::each_xor(&self.layers, &mut |_, with| {
            steps::each_source(with, &mut |b| any |= entry(b));
        });
        layers::each_cipher(&self.layers, &mut |r, _| {
            any |= r.unit_from_offset.is_some()
        });
        if let Some(f) = &self.fingerprint {
            steps::each_source(&f.message, &mut |b| any |= entry(b));
            steps::each_bytes(&f.key, &mut |b| any |= entry(b));
        }
        any
    }

    /// The plain bytes of `file`, what each layer kept to write it back, and how it was verified; why not.
    pub fn decrypt(&self, file: &[u8], ctx: &Context) -> std::result::Result<Opened, String> {
        self.usable()?;
        // One script host child for the whole open, however many script layers and ranges it runs.
        let _host = studio_script::host_scope();
        let run = Run::new(ctx, &self.params).naming(self.role_names());
        let (fits, made) = self.fits(file, &run)?;
        if fits == Some(false) {
            return Err(
                "it was sealed with another key (the recipe's key fingerprint does not match), so no layer was tried"
                    .into(),
            );
        }
        let (plain, kept) = layers::open(&self.layers, Zeroizing::new(file.to_vec()), &run, "")?;
        let tagged = run.tagged.get();
        // A recipe that says a tag verifies all of it, opened with none checked: read, but read only and unverified.
        let untagged = (self.verify == Verify::Tag && !tagged).then(|| {
            "its recipe says a tag verifies all of it, and none checked all of it: it opens read only".to_string()
        });
        // A key check that shows a key the open made: the recipe's format publishes it, so it saves only with key
        // writes allowed (the first [`super::steps::MAX_KEPT`] keys are compared).
        let publishes_key = self.check_publishes_key() || made.is_some_and(|m| run.shows_key(&m));
        let read_only = untagged
            .or_else(|| Kept::read_only_reason(&kept))
            .or_else(|| (publishes_key && !ctx.key_writes).then(|| KEY_WRITES.to_string()));
        let verification = match (tagged, fits) {
            (true, _) if run.unbound.get() => Verification::VerifiedChunks,
            (true, _) => Verification::VerifiedTag,
            (false, Some(true)) => Verification::KeyMatched,
            _ => Verification::Unverified,
        };
        Ok(Opened {
            plain,
            kept,
            verification,
            read_only,
            publishes_key,
        })
    }

    /// `plain` written back through every layer, innermost first, with what reading kept: new salts, nonces and IVs
    /// where the recipe does not pin them, the sizes and tags made again, the key fingerprint written again.
    pub fn encrypt(
        &self,
        plain: &[u8],
        ctx: &Context,
        kept: &[Kept],
    ) -> std::result::Result<Vec<u8>, String> {
        self.encrypt_noting(plain, ctx, kept).map(|s| s.bytes)
    }

    /// [`Self::encrypt`], with what the save's owner should be told: a recipe that wrote data combined directly with
    /// its key, its key writes allowed, says so ([`KEY_WRITES_SAVED`]).
    pub fn encrypt_noting(
        &self,
        plain: &[u8],
        ctx: &Context,
        kept: &[Kept],
    ) -> std::result::Result<Saved, String> {
        self.usable()?;
        // One script host child for the whole save, its reopen included.
        let _host = studio_script::host_scope();
        if let Some(why) = self.read_only_reason() {
            return Err(why);
        }
        if kept.len() != self.layers.len() {
            return Err("it was not read with this recipe".into());
        }
        if let Some(why) = Kept::read_only_reason(kept) {
            return Err(why);
        }
        let exposes = self.exposes_keys();
        if exposes && !ctx.key_writes {
            return Err(KEY_WRITES.into());
        }
        let (out, taint) = {
            let mut run = Run::new(ctx, &self.params)
                .naming(self.role_names())
                .sealing();
            let mut out =
                layers::seal(&self.layers, Zeroizing::new(plain.to_vec()), &run, kept, "")?;
            self.write_fingerprint(&mut out, &run)?;
            let taint = std::mem::replace(&mut run.taint, super::leak::Taint::off());
            (out, taint)
        };
        // Every save is opened again before it is given, as a new open with its own budget: one that would not read
        // back to `plain` is never written.
        let back = self.decrypt(&out, ctx).map_err(|why| {
            let mut why = why;
            cut(&mut why, 200);
            format!("it would not open again as written, so nothing was written ({why})")
        })?;
        if !super::reads_back(&back.plain, plain, layers::zero_fills(&self.layers)) {
            return Err(
                "it would open again to other bytes than were saved, so nothing was written (a layer reads bytes it changes)"
                    .into(),
            );
        }
        // A derived key never shows, but where the recipe's own key check states it; a role's own bytes, a
        // key-exposing layer's key or a published key check only when key writes are allowed, and then the save says so.
        if taint.is_published() && !ctx.key_writes {
            return Err(KEY_WRITES.into());
        }
        if let Some(why) = taint.refusal(&out, !ctx.key_writes) {
            return Err(why);
        }
        let warnings = (ctx.key_writes
            && (exposes || taint.is_published() || taint.shows_direct(&out)))
        .then(|| KEY_WRITES_SAVED.to_string())
        .into_iter()
        .collect();
        Ok(Saved {
            bytes: out.to_vec(),
            warnings,
        })
    }

    fn write_fingerprint(&self, out: &mut [u8], run: &Run) -> std::result::Result<(), String> {
        let Some(f) = &self.fingerprint else {
            return Ok(());
        };
        let made = fingerprint_of(f, run, out)?;
        let at =
            f.at.offset(out.len())
                .ok_or("its key check lies outside the file")?;
        run.taint.key_check(
            &made,
            at..at.saturating_add(f.len),
            made.get(..f.len).unwrap_or(&made),
        );
        out.get_mut(at..at.saturating_add(f.len))
            .ok_or("its key check lies outside the file")?
            .copy_from_slice(
                made.get(..f.len)
                    .ok_or("a key check is no longer than its hash")?,
            );
        Ok(())
    }

    /// Why it cannot open one file in memory, if it cannot: a recipe for a whole data.saf is read in pieces
    /// ([`super::saf::SafCrypt`]).
    pub fn usable(&self) -> std::result::Result<(), String> {
        match self.target {
            Target::Saf => Err(
                "this recipe is for a whole data.saf, read in pieces as its entries are read"
                    .into(),
            ),
            Target::Sah | Target::Entry => Ok(()),
        }
    }

    /// Whether the key files bound in `ctx` are those `file` was sealed with, by the recipe's fingerprint; `None` when
    /// it has none. Nothing is decrypted, and no key or MAC byte is ever said.
    pub fn key_fits(
        &self,
        file: &[u8],
        ctx: &Context,
    ) -> std::result::Result<Option<bool>, String> {
        self.fits(file, &Run::new(ctx, &self.params).naming(self.role_names()))
            .map(|(fits, _)| fits)
    }

    /// [`Self::key_fits`] within the open `run`.
    #[allow(clippy::type_complexity)] // whether it fits, and the whole check it made
    fn fits(
        &self,
        file: &[u8],
        run: &Run,
    ) -> std::result::Result<(Option<bool>, Option<Zeroizing<Vec<u8>>>), String> {
        let Some(f) = &self.fingerprint else {
            return Ok((None, None));
        };
        let made = fingerprint_of(f, run, file)?;
        let Some(stored) = f.at.bytes(file, f.len) else {
            return Ok((Some(false), None));
        };
        let want = made
            .get(..f.len)
            .ok_or("a key check is no longer than its hash")?;
        // Compared in constant time: how many bytes matched is never told.
        let diff = want
            .iter()
            .zip(stored)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        Ok((Some(diff == 0), Some(made)))
    }

    /// In words, for the dialog and the CLI: `name: AES-256-CBC, then zlib compressed`.
    pub fn words(&self) -> String {
        let parts: Vec<String> = self.layers.iter().map(Layer::words).collect();
        let name = if self.name.is_empty() {
            String::new()
        } else {
            format!("{}: ", self.name)
        };
        format!("{name}{}", parts.join(", then "))
    }
}

/// `text` cut to at most `max` bytes, at a character boundary (a plain `truncate` panics inside a multi-byte one).
pub fn cut(text: &mut String, max: usize) {
    let mut end = max.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

pub(crate) fn text_ok(text: &str, what: &str) -> std::result::Result<(), String> {
    if text.len() > MAX_TEXT {
        return Err(format!("{what} is at most {MAX_TEXT} bytes"));
    }
    Ok(())
}

#[path = "doc_check.rs"]
mod check;
#[path = "doc_trace.rs"]
mod trace;
#[path = "doc_verify.rs"]
mod verify;
pub use trace::LayerTrace;
pub(crate) use trace::{Step as TraceStep, entropy};

use check::layers_ok;
use verify::fingerprint_of;
pub use verify::{Fingerprint, FingerprintHash, Verification};

#[cfg(test)]
#[path = "doc_tests.rs"]
mod tests;
