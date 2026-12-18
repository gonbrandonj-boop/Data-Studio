//! An encrypted `data.sah` or `data.saf`: servers protect their client's files in many ways, each with its own key. A
//! recipe file ([`doc::RecipeDoc`]) states it as layers (ciphers in any block or stream mode, codecs, bytewise
//! ciphers, shuffles, frames, scripts); its cipher layers' [`Recipe`] says how one lies in its bytes: where the data
//! starts and ends, the mode, where the IV or nonce and the tag are, what is authenticated, whether it runs in chunks,
//! how the key file's bytes become the key, and where the size is kept.
//!
//! With a key the user gave ([`SahKey`]) the index is opened under the recipe the server owner stated for it, or else
//! under the first recipe [`detect`] finds whose plain bytes read as an index ([`Sah::parse`]; GCM's tags must check),
//! and it is written back under the same recipe and key, its header and trailer kept.
//!
//! [`Sah::parse`]: crate::sah::Sah::parse

mod budget;
mod cipher;
mod defaults;
pub mod detect;
pub mod doc;
#[cfg(test)]
mod edge2_tests;
#[cfg(test)]
mod edge3_tests;
#[cfg(test)]
mod edge4_tests;
#[cfg(test)]
mod edge5_tests;
#[cfg(test)]
mod edge6_tests;
#[cfg(test)]
mod edge7_tests;
#[cfg(test)]
mod edge8_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod edge_tests;
#[cfg(test)]
mod engb_layout_tests;
#[cfg(test)]
mod engb_tests;
mod engine;
pub mod evidence;
mod frame;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod frame_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod fuzz_tests;
pub mod help;
#[cfg(test)]
mod hostile_tests;
mod kdf;
pub(crate) mod layers;
mod leak;
pub mod mac;
pub mod near_miss;
pub mod owner;
mod primitives;
pub mod profile;
mod recipe;
pub mod saf;
mod schema;
pub(crate) mod script_layer;
mod steps;
pub mod text;

use zeroize::Zeroizing;

pub use budget::KeyCache;
pub use budget::Open as Operation;
pub(crate) use budget::not_cancelled;
pub use budget::{CANCELLED, CancelScope, cancel_scope};
pub use doc::PLAIN_SIZE_UNCONFIRMED;
pub use kdf::Hash;
pub use recipe::{Chunk, Iv, Kdf, Mode, Pos, Recipe, SizeField, Span, Step};

use crate::error::{FormatError, Result};
use cipher::BLOCK;

/// The fewest bytes a key file's reading may hold (a passphrase), and the fewest a key with its IV after it holds.
const MIN_KEY: usize = 1;
const MIN_SPLIT: usize = 16;
/// The most bytes a key file's reading may hold when it is used as a key or a secret a key is derived from by a
/// saved layout (a recipe file's steps take up to [`doc::MAX_KEY_BYTES`]).
const MAX_KEY: usize = 256;
/// How long the search for a recipe may take, all keys together. A debug build runs the same search many times slower:
/// its tests get the room a release build has.
const SEARCH_BUDGET: std::time::Duration =
    std::time::Duration::from_secs(if cfg!(debug_assertions) { 300 } else { 25 });

/// A data.sah key: the bytes of its key file (an AES key of 16, 24 or 32 bytes, optionally followed by a 16-byte IV,
/// or a secret a key is derived from), each way the file may be read ([`super::envelope::read_key_file`]: as text, as
/// raw bytes), and the recipe its owner stated, if any. `Debug` never shows the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct SahKey {
    forms: Vec<Zeroizing<Vec<u8>>>,
    /// How many of `forms`, from the first, are the file's likeliest readings: the search's costly stages are run for
    /// them before the others.
    primary: usize,
    layout: Option<Recipe>,
    /// A recipe file and the key files bound to its roles, tried in place of the search.
    recipe: Option<std::sync::Arc<Bound>>,
    /// The key file's bytes as they are on disk, when it was read from one: the structured search ([`detect`]) reads
    /// them in each form its space names.
    file: Option<std::sync::Arc<Zeroizing<Vec<u8>>>>,
}

/// A recipe file ([`doc::RecipeDoc`]) and the key files' bytes bound to its roles.
#[derive(Clone, PartialEq, Eq)]
pub struct Bound {
    pub doc: doc::RecipeDoc,
    roles: Vec<(String, Zeroizing<Vec<u8>>)>,
    /// Whether its owner turned the recipe's scripts on.
    scripts: bool,
    /// Whether its owner allowed it to save though it exposes its keys ([`doc::RecipeDoc::exposes_keys`]).
    key_writes: bool,
    /// The client's data.sah as stored, for a recipe of its data.saf or entries ([`doc::Context::index`]); set by the
    /// data.saf open that uses it.
    index: Option<std::sync::Arc<[u8]>>,
}

impl Bound {
    fn context(&self) -> doc::Context<'_> {
        doc::Context {
            scripts: self.scripts,
            key_writes: self.key_writes,
            ..doc::Context::new(&self.roles, "data.sah")
        }
    }
}

impl SahKey {
    /// The key of `bytes`: 1 to 256 of them.
    #[cfg(test)]
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        Self::from_forms(vec![bytes])
    }

    /// [`Self::from_forms`] with the likeliest readings apart: `primary`'s costly stages are searched before
    /// `fallback`'s.
    pub fn from_ranked_forms(primary: Vec<Vec<u8>>, fallback: Vec<Vec<u8>>) -> Result<Self> {
        let likeliest: Vec<Zeroizing<Vec<u8>>> =
            primary.iter().cloned().map(Zeroizing::new).collect();
        let mut key = Self::from_forms(primary.into_iter().chain(fallback).collect())?;
        // The forms kept keep their order: the primary ones kept come first.
        key.primary = key
            .forms
            .iter()
            .take_while(|f| likeliest.contains(f))
            .count();
        Ok(key)
    }

    /// The key a file may hold in each of `forms` (its readings, the likeliest first); those not 1 to 256 bytes are
    /// left out, and refused when none is.
    pub fn from_forms(forms: Vec<Vec<u8>>) -> Result<Self> {
        let first = forms.first().map_or(0, Vec::len);
        let mut kept: Vec<Zeroizing<Vec<u8>>> = Vec::new();
        for form in forms.into_iter().map(Zeroizing::new) {
            if (MIN_KEY..=MAX_KEY).contains(&form.len()) && !kept.contains(&form) {
                kept.push(form);
            }
        }
        if kept.is_empty() {
            return Err(FormatError::Key(format!(
                "a data.sah key is 16, 24 or 32 bytes (AES-128, -192 or -256), optionally followed by a 16-byte IV, or a \
                 secret of up to {MAX_KEY} bytes a key is derived from; this one is {first}"
            )));
        }
        Ok(Self {
            forms: kept,
            primary: 0,
            layout: None,
            recipe: None,
            file: None,
        })
    }

    /// A key that opens with `doc`, the bytes of a key file bound to each of its roles (read as its role's form says);
    /// refused when the recipe does not check, or a role has no file or one that does not read in its form.
    pub fn with_recipe(doc: doc::RecipeDoc, files: Vec<(String, Vec<u8>)>) -> Result<Self> {
        // Wiped when dropped, on every path out.
        let files: Vec<(String, Zeroizing<Vec<u8>>)> = files
            .into_iter()
            .map(|(name, bytes)| (name, Zeroizing::new(bytes)))
            .collect();
        let bad =
            |why: String| FormatError::Key(format!("this data.sah recipe cannot be used: {why}"));
        doc.check().map_err(bad)?;
        let mut roles = Vec::new();
        // A recipe that declares no roles takes a `key` file when one is given; with none, it is keyless (a step that
        // reads the key then says no file is bound to it).
        let keyless = doc.roles.is_empty() && !files.iter().any(|(r, _)| r == "key");
        for name in doc.role_names().into_iter().filter(|_| !keyless) {
            let form = doc
                .roles
                .iter()
                .find(|r| r.name == name)
                .map_or(studio_crypt::keytext::KeyForm::Text, |r| r.form.clone());
            let Some((_, raw)) = files.iter().find(|(r, _)| *r == name) else {
                return Err(bad(format!(
                    "no key file for its role {:?}",
                    truncated(&name)
                )));
            };
            // Never quoting the file: only that it does not read in its form.
            let read = studio_crypt::keytext::read(&form, raw, doc::MAX_KEY_FILE)
                .or_else(|e| password_in_its_code_page(&form, raw).ok_or(e))
                .map_err(|_| {
                    bad(format!(
                        "role {:?}: its key file does not read as its form says",
                        truncated(&name)
                    ))
                })?;
            roles.push((name, read));
        }
        Ok(Self {
            forms: Vec::new(),
            primary: 0,
            layout: None,
            recipe: Some(std::sync::Arc::new(Bound {
                doc,
                roles,
                scripts: false,
                key_writes: false,
                index: None,
            })),
            file: None,
        })
    }

    /// This key with the bytes of the file it was read from (kept wiped on drop), for the structured search.
    pub fn with_file(mut self, raw: &[u8]) -> Self {
        self.file = Some(std::sync::Arc::new(Zeroizing::new(raw.to_vec())));
        self
    }

    /// What the structured search reads: the key file's bytes, else each reading of it; none for a key with a recipe.
    pub(crate) fn search_bytes(&self) -> Vec<Zeroizing<Vec<u8>>> {
        match (&self.recipe, &self.file) {
            (Some(_), _) => Vec::new(),
            (None, Some(f)) => vec![Zeroizing::new(f.to_vec())],
            (None, None) => self.forms.clone(),
        }
    }

    /// This key with its recipe's scripts turned on (its owner's choice, per recipe): off, a script layer refuses to
    /// run.
    pub fn with_scripts(self, on: bool) -> Self {
        let recipe = self.recipe.map(|b| {
            std::sync::Arc::new(Bound {
                scripts: on,
                ..(*b).clone()
            })
        });
        Self { recipe, ..self }
    }

    /// This key with its recipe allowed to save though it combines its key with the data directly (its owner's
    /// choice, per recipe): off, such a recipe opens read only.
    pub fn with_key_writes(self, on: bool) -> Self {
        let recipe = self.recipe.map(|b| {
            std::sync::Arc::new(Bound {
                key_writes: on,
                ..(*b).clone()
            })
        });
        Self { recipe, ..self }
    }

    pub fn recipe(&self) -> Option<&doc::RecipeDoc> {
        self.recipe.as_ref().map(|b| &b.doc)
    }

    /// Why its recipe does not open `file` (named `name`), or that it does ([`doc::RecipeDoc::near_miss`]), with the
    /// key files bound to it, which never leave it; `index` is the client's data.sah as stored, for a data.saf recipe.
    /// None for a key without a recipe.
    pub fn near_miss(
        &self,
        file: &[u8],
        name: &str,
        index: Option<&[u8]>,
    ) -> Option<near_miss::NearMiss> {
        let bound = self.recipe.as_ref()?;
        let ctx = doc::Context {
            name,
            path: name,
            index,
            ..bound.context()
        };
        Some(bound.doc.near_miss(file, &ctx))
    }

    /// This key with the recipe its owner stated, after [`Recipe::check`].
    pub fn with_layout(self, layout: Recipe) -> Result<Self> {
        layout.check().map_err(|why| {
            FormatError::Key(format!("this data.sah layout cannot be used: {why}"))
        })?;
        Ok(Self {
            layout: Some(layout),
            ..self
        })
    }

    /// The likeliest reading of its file.
    #[cfg(test)]
    pub(crate) fn first_form(&self) -> &[u8] {
        &self.forms[0]
    }

    pub fn layout(&self) -> Option<&Recipe> {
        self.layout.as_ref()
    }

    /// Each way the bytes read, in each form: all of them as the key (or a KDF's input), and an AES key then a 16-byte
    /// IV.
    pub(crate) fn readings(&self) -> impl Iterator<Item = (&[u8], Option<[u8; BLOCK]>)> {
        self.readings_in_forms().map(|(_, input, iv)| (input, iv))
    }

    /// [`Self::readings`], each with the whole form it is read from (a MAC key may be another part of it).
    fn readings_in_forms(&self) -> impl Iterator<Item = (&[u8], &[u8], Option<[u8; BLOCK]>)> {
        self.forms.iter().flat_map(|form| {
            let all = &form[..];
            let split = all
                .len()
                .checked_sub(BLOCK)
                .filter(|n| *n >= MIN_SPLIT)
                .map(|n| (&all[..n], Some(cipher::block_of(&all[n..]))));
            // Two keys of one length side by side (Fernet's: a MAC key, then the AES key; or the AES key, then a MAC key).
            let halves = matches!(all.len(), 32 | 64)
                .then(|| [(&all[..all.len() / 2], None), (&all[all.len() / 2..], None)])
                .into_iter()
                .flatten();
            std::iter::once((all, None))
                .chain(split)
                .chain(halves)
                .map(move |(input, iv)| (all, input, iv))
        })
    }

    /// Whether reading `reading` is of one of the key file's likeliest forms (all are, when none is told apart): its
    /// costly stages are searched before the others'.
    fn strong(&self, reading: usize) -> bool {
        let form = self.form_of(reading);
        self.primary == 0
            || self.forms[..self.primary]
                .iter()
                .any(|f| f.as_slice() == form)
    }

    /// The whole form reading `reading` is read from.
    fn form_of(&self, reading: usize) -> &[u8] {
        self.readings_in_forms()
            .nth(reading)
            .map_or(&[][..], |(form, _, _)| form)
    }
}

impl std::fmt::Debug for SahKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let stated = if self.layout.is_some() {
            ", its layout stated"
        } else {
            ""
        };
        match &self.recipe {
            Some(b) => write!(
                f,
                "SahKey(recipe {:?}, {} roles)",
                truncated(&b.doc.name),
                b.roles.len()
            ),
            None => write!(
                f,
                "SahKey({} bytes{stated})",
                self.forms.first().map_or(0, |f| f.len())
            ),
        }
    }
}

/// How an index was encrypted: its recipe, the key that opened it (and which reading of it), the AES key that gave,
/// and the file's header and trailer, to write it back the same way. Two are equal by their recipe and key: the
/// header changes with each new nonce.
#[derive(Clone)]
pub struct Encryption {
    pub recipe: Recipe,
    pub key: SahKey,
    /// Which of the key's readings opened it.
    reading: usize,
    aes: Zeroizing<Vec<u8>>,
    head: Vec<u8>,
    tail: Vec<u8>,
    /// How many plain bytes another recipe the search found as likely reads otherwise (CBC chunks numbered another
    /// way): not 0, the file opens read only.
    unsure: usize,
}

impl PartialEq for Encryption {
    fn eq(&self, other: &Self) -> bool {
        self.recipe == other.recipe
            && self.key == other.key
            && self.reading == other.reading
            // A salt made anew with each save makes a new AES key each time.
            && (self.recipe.fresh_salt || self.aes == other.aes)
    }
}

impl Eq for Encryption {}

impl std::fmt::Debug for Encryption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Encryption({})", self.words())
    }
}

impl Encryption {
    /// The key file's bytes as read, and the IV it gives.
    fn parts(&self) -> (&[u8], Option<[u8; BLOCK]>) {
        self.key.readings().nth(self.reading).unwrap_or((&[], None))
    }

    /// How many plain bytes an as likely recipe reads otherwise: not 0, the index is read only.
    pub fn unsure(&self) -> usize {
        self.unsure
    }

    /// How its open was known to be right: by its tag or HMAC, else only by the index reading whole.
    pub fn verification(&self) -> doc::Verification {
        self.recipe
            .tag_label(None)
            .unwrap_or(doc::Verification::VerifiedStructure)
    }

    /// In words: `AES-256-GCM, a 64-byte header, its nonce at byte 16, its tag at byte 28, its size at byte 8`.
    pub fn words(&self) -> String {
        self.recipe.words(self.aes.len() * 8)
    }

    /// The plain bytes of `bytes` (this index's file, or its data.saf encrypted the same way, with its own nonce, IV or
    /// salt): `None` when they do not decrypt.
    pub fn plain(&self, bytes: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        // Charged and cached as a recipe file's open is (an RC4 drop made once).
        let _open = budget::Open::begin();
        let (input, key_iv) = self.parts();
        let recipe = &self.recipe;
        let aes = recipe.key(input, bytes)?;
        let keys = mac::MacKeys {
            input,
            whole: self.key.form_of(self.reading),
            aes: &aes,
        };
        if !mac::checks(recipe, &text::inner(recipe.text, bytes)?, &keys) {
            return None;
        }
        let key_iv = recipe.key_iv(input, bytes, &aes, key_iv.as_ref().map(|b| &b[..]));
        recipe.decrypt(bytes, &aes, key_iv.as_deref().map(|v| &v[..]))
    }

    /// `plain` encrypted as this index was: the same recipe and key, the same header and trailer, a new nonce or IV.
    pub fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        let (input, key_iv) = self.parts();
        // The salt is placed with the nonce, size and tag, never over them, and the key derived from it as written.
        let derive = |file: &[u8]| {
            let aes = self.recipe.key(input, file)?;
            let iv = self
                .recipe
                .key_iv(input, file, &aes, key_iv.as_ref().map(|b| &b[..]));
            Some((aes, iv))
        };
        let sealed = {
            let _open = budget::Open::begin();
            let mut sealed = self
                .recipe
                .encrypt(&self.head, &self.tail, &derive, plain)?;
            mac::seal(
                &self.recipe,
                input,
                self.key.form_of(self.reading),
                &mut sealed,
                &|_| {},
            )
            .map_err(|why| FormatError::Key(format!("data.sah: {why}")))?;
            sealed
        };
        let out = self.recipe.outer(sealed);
        // Every save is opened again before it is given: one that would not read back to `plain` is never written.
        if self.plain(&out).is_none_or(|back| {
            !reads_back(
                &back,
                plain,
                self.recipe.pad() == Some(recipe::Pad::ZeroFill),
            )
        }) {
            return Err(FormatError::Key(
                "data.sah: it would not open again as written, so nothing was written".into(),
            ));
        }
        Ok(out)
    }

    /// Whether every save writes the same nonce or IV (its format's, or one made from the key): kept so, as the client
    /// reads only that one, but it weakens the encryption.
    pub fn reuses_nonce(&self) -> bool {
        self.recipe.reuses_nonce()
    }
}

/// Whether `back`, a save opened again, is `plain`: or `plain` and the zeros an unpadded block mode fills its last block
/// with, as every reader takes them.
pub(crate) fn reads_back(back: &[u8], plain: &[u8], zero_fill: bool) -> bool {
    back.strip_prefix(plain).is_some_and(|fill| {
        fill.is_empty() || (zero_fill && fill.len() < 2 * BLOCK && fill.iter().all(|&b| b == 0))
    })
}

/// At most 40 characters of `name`, for messages.
/// A password file written in the code page its program hashes (a CP949 or CP1252 file, not UTF-8): read in that
/// code page, then as its form says.
fn password_in_its_code_page(
    form: &studio_crypt::keytext::KeyForm,
    raw: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    use studio_crypt::keytext::{KeyForm, TextEncoding};
    let KeyForm::Password {
        encoding: TextEncoding::CodePage(label),
    } = form
    else {
        return None;
    };
    let enc = encoding_rs::Encoding::for_label_no_replacement(label.as_bytes())?;
    let text = Zeroizing::new(
        enc.decode_without_bom_handling_and_without_replacement(raw)?
            .into_owned(),
    );
    studio_crypt::keytext::read(form, text.as_bytes(), doc::MAX_KEY_BYTES).ok()
}

fn truncated(name: &str) -> String {
    name.chars().take(40).collect()
}

/// An index opened with a recipe file: the key that holds it, and what each layer kept to write it back.
#[derive(Clone)]
pub struct Layered {
    pub key: SahKey,
    kept: Vec<doc::Kept>,
    /// How its open was known to be right.
    pub verification: doc::Verification,
    /// Why this file cannot be written back, beyond its recipe's reason ([`doc::Opened::read_only`]).
    read_only: Option<String>,
    /// Whether it was taken only because it puts the index's files within data.saf, which nothing has proven yet
    /// ([`super::Sah::confirm_places`]).
    pub(super) unplaced: bool,
}

/// Why an index [`Layered::unplaced`] is not saved.
const UNPLACED: &str = "with no recipe, data.sah names files past the end of data.saf, and no file shows that the \
     recipe gives their right places (a tag that checks, or a texture, picture or sound that starts as one), so \
     data.saf may be cut short instead";

impl PartialEq for Layered {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for Layered {}

impl std::fmt::Debug for Layered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Layered({})", self.words())
    }
}

impl Layered {
    /// The plain bytes of `bytes` (this index's file) under its recipe.
    pub fn plain(&self, bytes: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let bound = self.key.recipe.as_ref()?;
        bound
            .doc
            .decrypt(bytes, &bound.context())
            .ok()
            .map(|o| o.plain)
    }

    /// `plain` written back through the recipe's layers; refused when a layer cannot be (a script with no `encode`).
    pub fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        self.seal_noting(plain).map(|s| s.bytes)
    }

    /// Whether a cipher layer of its recipe writes the same nonce or IV with every save ([`doc::RecipeDoc::reuses_nonce`]).
    pub fn reuses_nonce(&self) -> bool {
        self.key.recipe().is_some_and(doc::RecipeDoc::reuses_nonce)
    }

    /// Why it cannot be written back, naming the layer, if it cannot: its recipe's reason, or this file's.
    pub fn read_only_reason(&self) -> Option<String> {
        let bound = self.key.recipe.as_ref()?;
        let exposed =
            (bound.doc.exposes_keys() && !bound.key_writes).then(|| doc::KEY_WRITES.into());
        bound
            .doc
            .read_only_reason()
            .or(exposed)
            .or_else(|| self.read_only.clone())
            .or_else(|| self.unplaced.then(|| UNPLACED.to_owned()))
    }

    pub fn words(&self) -> String {
        let words = self
            .key
            .recipe()
            .map_or_else(String::new, doc::RecipeDoc::words);
        format!("{words}; {}", self.verification.words())
    }

    /// [`Self::seal`], with what the save's owner should be told ([`doc::Saved`]).
    pub fn seal_noting(&self, plain: &[u8]) -> Result<doc::Saved> {
        let bad = |why: String| {
            FormatError::Key(format!(
                "data.sah could not be written with its recipe: {why}"
            ))
        };
        let Some(bound) = &self.key.recipe else {
            return Err(bad("it has no recipe".into()));
        };
        if let Some(why) = self.read_only_reason() {
            return Err(bad(format!("it is read only: {why}")));
        }
        bound
            .doc
            .encrypt_noting(plain, &bound.context(), &self.kept)
            .map_err(bad)
    }
}

/// The plain index in `bytes` under the first key whose recipe file opens it and `reads` takes.
///
/// Not opened: why the first key with a recipe did not open it, when one was tried (none, when no key has a recipe).
pub fn open_layered<T>(
    bytes: &[u8],
    keys: &[SahKey],
    reads: impl Fn(&[u8]) -> Option<T>,
) -> std::result::Result<(T, Layered), Option<String>> {
    // Each recipe is bounded by its own limits; all of them together by the search budget, checked between keys.
    let deadline = std::time::Instant::now() + SEARCH_BUDGET;
    // One script host child for the whole open, every key's recipe tried in it.
    let _host = studio_script::host_scope();
    let mut first = None;
    for key in keys {
        // A recipe for a data.saf or its entries is never tried on the index.
        let Some(bound) = key
            .recipe
            .as_ref()
            .filter(|b| b.doc.target == doc::Target::Sah)
        else {
            continue;
        };
        if std::time::Instant::now() >= deadline {
            first.get_or_insert_with(|| "the time to try recipes ran out".to_string());
            break;
        }
        let opened = match bound.doc.decrypt(bytes, &bound.context()) {
            Ok(o) => o,
            Err(why) => {
                first.get_or_insert(why);
                continue;
            }
        };
        let Some(index) = reads(&opened.plain) else {
            first.get_or_insert_with(|| {
                "it opened, but to bytes that are not an index (a wrong key, or another recipe)"
                    .to_string()
            });
            continue;
        };
        return Ok((
            index,
            Layered {
                key: key.clone(),
                kept: opened.kept,
                verification: opened.verification.with_structure(true, bound.doc.verify),
                read_only: opened.read_only,
                unplaced: false,
            },
        ));
    }
    Err(first)
}

/// The plain index in `bytes` and how it was encrypted, for the first key, reading and recipe under which `reads`
/// takes the plain bytes; `None` when none does. A key whose owner stated its recipe is tried only under that one.
pub fn open<T>(
    bytes: &[u8],
    keys: &[SahKey],
    reads: impl Fn(&[u8]) -> Option<T>,
    rank: impl Fn(&T) -> usize,
) -> Option<(T, Encryption)> {
    // Stated layouts first: a key with one takes only the reading it names (the IV in the key file or not).
    let mut search = Vec::new();
    for key in keys {
        for (reading, (input, key_iv)) in key.readings().enumerate() {
            match &key.layout {
                // A key file's IV is read for a layout that takes it; any other reading is tried whole.
                Some(stated) if (stated.iv == Iv::FromKey) == key_iv.is_some() => {
                    if let Some(found) =
                        attempt(bytes, key, reading, key_iv, stated.clone(), &reads)
                    {
                        return Some(found);
                    }
                }
                Some(_) => {}
                None => search.push((key, reading, input, key_iv)),
            }
        }
    }
    // Then the search, each stage over every key before the next: a cheap layout under the second key is found before
    // an expensive one is tried under the first. A hopeless file is given up on once the budget is spent.
    let deadline = std::time::Instant::now() + SEARCH_BUDGET;
    // The file as it is, and the bytes its text holds when it is base64 or hex.
    let mut sealed: Vec<(Option<text::TextForm>, std::borrow::Cow<'_, [u8]>)> =
        vec![(None, std::borrow::Cow::Borrowed(bytes))];
    sealed.extend(
        text::TextForm::of(bytes)
            .into_iter()
            .map(|(f, b)| (Some(f), std::borrow::Cow::Owned(b))),
    );
    // The cheap stages for every reading; then the rest for readings that are a key's length, then for the others (a
    // hex key's text taken as a passphrase).
    let cheap = (0..detect::CHEAP_STAGES).map(|s| (s, None));
    let costly = |strong| (detect::CHEAP_STAGES..detect::STAGES).map(move |s| (s, Some(strong)));
    for (stage, tier) in cheap.chain(costly(true)).chain(costly(false)) {
        let mut found: Vec<(T, Encryption)> = Vec::new();
        for &(key, reading, input, key_iv) in &search {
            if tier.is_some_and(|strong| key.strong(reading) != strong) {
                continue;
            }
            for (form, inner) in &sealed {
                if std::time::Instant::now() >= deadline {
                    return None;
                }
                for mut r in detect::stage(inner, input, key_iv, stage) {
                    r.text = *form;
                    found.extend(attempt(bytes, key, reading, key_iv, r, &reads));
                }
            }
        }
        // Recipes that open it alike in all that is checked may still read some bytes differently (CBC's other chunk
        // IVs garble a block each): `rank` picks among them, the first of the best.
        // Then, as GCM's tags check whatever they cover, the recipe that reads more plain bytes (a first chunk alone
        // checks too, the rest taken for a trailer).
        // Then the reading with fewer bytes that are neither zero nor text (a garbled block, or a trailer read as data).
        // Among equals, the first found, the simplest; when another of them reads some bytes otherwise, read only.
        let scored: Vec<_> = found
            .into_iter()
            .map(|f| {
                let plain = f.1.plain(bytes).unwrap_or_default();
                let covered = match f.1.recipe.aead() {
                    true => plain.len(),
                    false => 0,
                };
                let noise = plain
                    .iter()
                    .filter(|&&b| b != 0 && !(0x20..0x7F).contains(&b))
                    .count();
                ((rank(&f.0), covered, usize::MAX - noise), plain, f)
            })
            .collect();
        let Some(top) = scored.iter().map(|s| s.0).max() else {
            continue;
        };
        let mut best = scored.into_iter().filter(|s| s.0 == top);
        if let Some((_, plain, mut f)) = best.next() {
            // As likely a recipe that reads some bytes otherwise: which is right is not known, so it is not written.
            // Bytes one reads and the other keeps as a trailer are no doubt: both write them back as they were.
            f.1.unsure = best
                .map(|(_, other, _)| {
                    plain
                        .iter()
                        .zip(other.iter())
                        .filter(|(a, b)| a != b)
                        .count()
                })
                .max()
                .unwrap_or(0);
            // An HMAC it keeps beside the data, to check and write anew.
            let e = &mut f.1;
            let (input, _) = e.key.readings().nth(e.reading).unwrap_or((&[], None));
            let keys = mac::MacKeys {
                input,
                whole: e.key.form_of(e.reading),
                aes: &e.aes,
            };
            if let Some(inner) = text::inner(e.recipe.text, bytes) {
                let found = mac::MacField::find(&e.recipe, &inner, &keys);
                // Kept only where a save can write it again (its check passes).
                e.recipe.mac = found.filter(|&m| {
                    Recipe {
                        mac: Some(m),
                        ..e.recipe.clone()
                    }
                    .check()
                    .is_ok()
                });
            }
            return Some(f);
        }
    }
    None
}

/// `bytes` opened under `recipe` with `key`'s reading `reading`, when `reads` takes the plain bytes.
fn attempt<T>(
    bytes: &[u8],
    key: &SahKey,
    reading: usize,
    key_iv: Option<[u8; BLOCK]>,
    recipe: Recipe,
    reads: &impl Fn(&[u8]) -> Option<T>,
) -> Option<(T, Encryption)> {
    // Only a recipe a save can use: one its check refuses would open but never write.
    recipe.check().ok()?;
    let _open = budget::Open::begin();
    let (input, _) = key.readings().nth(reading)?;
    let aes = recipe.key(input, bytes)?;
    let keys = mac::MacKeys {
        input,
        whole: key.form_of(reading),
        aes: &aes,
    };
    if !mac::checks(&recipe, &text::inner(recipe.text, bytes)?, &keys) {
        return None;
    }
    let iv = recipe.key_iv(input, bytes, &aes, key_iv.as_ref().map(|b| &b[..]));
    let plain = recipe.decrypt(bytes, &aes, iv.as_deref().map(|v| &v[..]))?;
    let read = reads(&plain)?;
    let (head, tail) = recipe.ends(bytes)?;
    Some((
        read,
        Encryption {
            recipe,
            key: key.clone(),
            reading,
            aes,
            head,
            tail,
            unsure: 0,
        },
    ))
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A header or trailer of `n` bytes that is not all one value (so no IV or salt in it repeats another).
    pub(crate) fn filler(n: usize, seed: u8) -> Vec<u8> {
        (0..n)
            .map(|i| (i as u8).wrapping_mul(37).wrapping_add(seed))
            .collect()
    }

    /// `plain` encrypted in `recipe` with `key` (its last 16 bytes the IV for [`Iv::FromKey`]), the header `head`
    /// (else filler) and a filler trailer.
    pub(crate) fn encrypt_with(
        plain: &[u8],
        key: &[u8],
        recipe: &Recipe,
        head: Option<&[u8]>,
    ) -> Vec<u8> {
        let head = head.map_or_else(|| filler(recipe.header, 11), <[u8]>::to_vec);
        let tail = filler(recipe.trailer, 201);
        let key = SahKey::from_bytes(key.to_vec()).unwrap_or_else(|e| panic!("{e}"));
        let reading = key
            .readings()
            .position(|(_, iv)| iv.is_some() == (recipe.iv == Iv::FromKey))
            .unwrap_or_else(|| panic!("no reading"));
        let (input, _) = key
            .readings()
            .nth(reading)
            .unwrap_or_else(|| panic!("no reading"));
        let around: Vec<u8> = head.iter().chain(&tail).copied().collect();
        let aes = recipe
            .key(input, &around)
            .unwrap_or_else(|| panic!("no key"));
        Encryption {
            recipe: recipe.clone(),
            key: key.clone(),
            reading,
            aes,
            head,
            tail,
            unsure: 0,
        }
        .seal(plain)
        .unwrap_or_else(|e| panic!("{e}"))
    }

    pub(crate) fn encrypt(plain: &[u8], key: &[u8], recipe: &Recipe) -> Vec<u8> {
        encrypt_with(plain, key, recipe, None)
    }

    /// A recipe of `mode` with no header, the rest as given by `f`.
    pub(crate) fn recipe(mode: Mode, f: impl FnOnce(&mut Recipe)) -> Recipe {
        let mut r = Recipe {
            mode,
            ..Recipe::default()
        };
        f(&mut r);
        r
    }

    /// The ESAH tool's layout: a 64-byte header (signature, version 1, flags 1, the plain size, the nonce, the tag,
    /// 20 zero bytes), then GCM.
    pub(crate) fn envelope(signature: &[u8; 4]) -> (Recipe, Vec<u8>) {
        let r = recipe(Mode::Gcm, |r| {
            r.header = 64;
            r.iv = Iv::At {
                pos: Pos::start(16),
            };
            r.tag = Some(Pos::start(28));
            r.size = Some(SizeField::le(Pos::start(8), 8));
        });
        let mut head = signature.to_vec();
        head.extend(1u16.to_le_bytes());
        head.extend(1u16.to_le_bytes());
        head.resize(64, 0);
        (r, head)
    }
}
