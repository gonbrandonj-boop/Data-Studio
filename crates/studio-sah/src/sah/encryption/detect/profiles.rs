//! Rungs 2 and 3: a recipe the app saved for a key file (its profile, found by the key file's fingerprint), then the
//! recipe files the app knows, each tried with each key file bound to its one role.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::super::doc::{self, Context, RecipeDoc};
use super::Options;
use super::solve::Found;

/// A saved recipe for one key file: the SHA-256 of the key file's bytes (hex) and the recipe it opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub fingerprint: String,
    pub recipe: RecipeDoc,
    /// The role the key file is bound to in `recipe`.
    pub role: String,
}

/// The app's saved profiles.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profiles {
    pub entries: Vec<Profile>,
}

impl Profiles {
    /// The profiles for key file `key`'s bytes.
    pub fn of<'a>(&'a self, key: &[u8]) -> impl Iterator<Item = &'a Profile> {
        let print = fingerprint(key);
        self.entries.iter().filter(move |p| p.fingerprint == print)
    }

    /// A profile for `found`, which opened with key file `key`.
    pub fn profile(key: &[u8], found: &Found) -> Profile {
        Profile {
            fingerprint: fingerprint(key),
            recipe: found.recipe.clone(),
            role: found.role.clone(),
        }
    }
}

/// A key file's fingerprint: the SHA-256 of its bytes, in hex. It names the file without holding it.
pub fn fingerprint(key: &[u8]) -> String {
    let d = studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha256, &[key]);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// `doc` run with key file `key` bound to `role`, when `reads` takes what it opens.
fn try_doc(
    file: &[u8],
    doc: &RecipeDoc,
    role: &str,
    key: &[u8],
    key_file: usize,
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    rung: &str,
) -> Option<Found> {
    if doc.check().is_err() || doc.role_names() != [role.to_owned()] {
        return None;
    }
    let form = doc
        .roles
        .iter()
        .find(|r| r.name == role)
        .map_or(studio_crypt::keytext::KeyForm::Text, |r| r.form.clone());
    let bytes: Zeroizing<Vec<u8>> =
        studio_crypt::keytext::read(&form, key, doc::MAX_KEY_BYTES).ok()?;
    let roles = [(role.to_owned(), bytes)];
    let opened = doc.decrypt(file, &Context::new(&roles, "data.sah")).ok()?;
    reads(&opened.plain)?;
    Some(Found {
        key_file,
        role: role.to_owned(),
        label: opened.verification.with_structure(true, doc.verify),
        words: doc.words(),
        recipe: doc.clone(),
        rung: rung.into(),
    })
}

/// The first profile, then library recipe, that opens `file` with one of `keys`.
pub(super) fn try_rungs(
    file: &[u8],
    keys: &[Zeroizing<Vec<u8>>],
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    options: &Options,
) -> Option<Found> {
    for (i, key) in keys.iter().enumerate() {
        for p in options.profiles.of(key) {
            if let Some(f) = try_doc(file, &p.recipe, &p.role, key, i, reads, "profile") {
                return Some(f);
            }
        }
    }
    for doc in &options.library {
        let [role] = &doc.role_names()[..] else {
            continue;
        };
        for (i, key) in keys.iter().enumerate() {
            if let Some(f) = try_doc(file, doc, role, key, i, reads, "library") {
                return Some(f);
            }
        }
    }
    None
}
