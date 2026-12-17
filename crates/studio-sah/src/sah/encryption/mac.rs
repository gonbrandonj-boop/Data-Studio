//! An HMAC-SHA256 the file keeps beside its encrypted data (encrypt-then-MAC, Fernet's): found once a recipe opens the
//! file, checked whenever it is read, and written anew whenever it is written.

use hmac::{Hmac, KeyInit as _, Mac as _};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::recipe::{Iv, Pos, Recipe};

pub(crate) const LEN: usize = 32;

/// Which bytes key the MAC: all of them are of the cipher layer's own key file (its role's bytes as its key steps made
/// them, `Input`), or the cipher key derived from them (`Aes`). `Whole` and the halves are of the key file as its form
/// decodes it, before any reading takes the AES key and IV from it (for a stated AES layout; in a recipe file, the
/// same bytes as `Input`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MacKey {
    /// The key file's bytes as read for the AES key.
    Input,
    /// The key file's bytes, all of them (as decoded).
    Whole,
    /// Their first half (Fernet's signing key).
    FirstHalf,
    /// Their second half.
    SecondHalf,
    /// The AES key.
    Aes,
}

/// The bytes a MAC may be keyed by.
pub(crate) struct MacKeys<'a> {
    pub input: &'a [u8],
    pub whole: &'a [u8],
    pub aes: &'a [u8],
}

/// HMAC-SHA256 of the bytes from `from` to `to`, kept at `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MacField {
    pub at: Pos,
    pub key: MacKey,
    pub from: Pos,
    pub to: Pos,
}

/// Whether `file` (its sealed bytes, past any text form) holds `recipe`'s HMAC; true when it has none.
pub(crate) fn checks(recipe: &Recipe, file: &[u8], keys: &MacKeys) -> bool {
    recipe.mac.is_none_or(|m| m.holds(file, keys))
}

/// `recipe`'s HMAC, if it has one, written over `sealed`: keyed by the key file's bytes as read (`input`; `whole`, as
/// decoded) or by the key they derive for these sealed bytes.
pub(crate) fn seal(
    recipe: &Recipe,
    input: &[u8],
    whole: &[u8],
    sealed: &mut [u8],
    taint: &dyn Fn(&[u8]),
) -> Result<(), String> {
    let Some(mac) = recipe.mac else {
        return Ok(());
    };
    // Derived again for the bytes as sealed (a salt may be new): its work is the open's.
    super::budget::charge(recipe.kdf_work())?;
    let aes = recipe
        .key_inner(input, sealed)
        .ok_or("its key could not be derived again")?;
    taint(&aes);
    let keys = MacKeys {
        input,
        whole,
        aes: &aes,
    };
    mac.write(sealed, &keys)
        .ok_or_else(|| "its HMAC has no place".into())
}

fn key_of<'a>(key: MacKey, k: &MacKeys<'a>) -> &'a [u8] {
    match key {
        MacKey::Input => k.input,
        MacKey::Whole => k.whole,
        MacKey::FirstHalf => &k.whole[..k.whole.len() / 2],
        MacKey::SecondHalf => &k.whole[k.whole.len() / 2..],
        MacKey::Aes => k.aes,
    }
}

/// HMAC-SHA256 of `data` under `key`; none if the key were refused (HMAC takes any length, so never).
fn hmac(key: &[u8], data: &[u8]) -> Option<[u8; LEN]> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).ok()?;
    m.update(data);
    Some(m.finalize().into_bytes().into())
}

impl MacField {
    /// The MAC `file` (the sealed bytes) should hold; `None` when its places do not fit it.
    pub(crate) fn compute(&self, file: &[u8], keys: &MacKeys) -> Option<[u8; LEN]> {
        let (from, to) = (self.from.offset(file.len())?, self.to.offset(file.len())?);
        hmac(key_of(self.key, keys), file.get(from..to)?)
    }

    /// Whether `file` holds its MAC (every byte compared).
    pub(crate) fn holds(&self, file: &[u8], keys: &MacKeys) -> bool {
        let (Some(want), Some(at)) = (self.compute(file, keys), self.at.offset(file.len())) else {
            return false;
        };
        file.get(at..at + LEN)
            .is_some_and(|got| got.iter().zip(want).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0)
    }

    /// `file` with its MAC written anew.
    pub(crate) fn write(&self, file: &mut [u8], keys: &MacKeys) -> Option<()> {
        let want = self.compute(file, keys)?;
        let at = self.at.offset(file.len())?;
        file.get_mut(at..at + LEN)?.copy_from_slice(&want);
        Some(())
    }

    /// The MAC a file opened by `recipe` keeps, if one of the usual ones: in its trailer's last 32 bytes over what is
    /// before it, or in its header over the data, keyed by the key file, either half of it, or the AES key. Each MAC is
    /// computed once and looked for.
    pub(crate) fn find(recipe: &Recipe, file: &[u8], keys: &MacKeys) -> Option<Self> {
        let len = file.len();
        let data_end = len.checked_sub(recipe.trailer)?;
        let mut kinds = vec![MacKey::Input, MacKey::Aes];
        if keys.whole != keys.input {
            kinds.push(MacKey::Whole);
        }
        if keys.whole.len() >= 2 && keys.whole.len().is_multiple_of(2) {
            kinds.extend([MacKey::FirstHalf, MacKey::SecondHalf]);
        }
        if recipe.trailer >= LEN {
            let mut starts = vec![0, recipe.header];
            if let Iv::At { pos } = recipe.iv
                && !pos.from_end
            {
                starts.push(pos.at);
            }
            starts.dedup();
            for from in starts {
                for &key in &kinds {
                    let f = Self {
                        at: Pos::end(LEN),
                        key,
                        from: Pos::start(from),
                        to: Pos::end(LEN),
                    };
                    if apart(recipe, len, len - LEN) && f.holds(file, keys) {
                        return Some(f);
                    }
                }
            }
        }
        // Not in a header GCM authenticates: the tag would cover the MAC written after it.
        if recipe.header >= LEN && !recipe.aad_header {
            let head = file.get(..recipe.header)?;
            for &key in &kinds {
                let want = hmac(key_of(key, keys), file.get(recipe.header..data_end)?)?;
                if let Some(at) = head.windows(LEN).position(|w| w == want)
                    && apart(recipe, len, at)
                {
                    return Some(Self {
                        at: Pos::start(at),
                        key,
                        from: Pos::start(recipe.header),
                        to: Pos::end(len - data_end),
                    });
                }
            }
        }
        None
    }
}

/// Whether a MAC at byte `at` of a `len`-byte file leaves the recipe's IV, tag and size field alone.
fn apart(recipe: &Recipe, len: usize, at: usize) -> bool {
    let mut fields = Vec::new();
    if let Iv::At { pos } = recipe.iv {
        fields.push((pos, recipe.nonce_len.unwrap_or(super::BLOCK)));
    }
    fields.extend(recipe.tag.map(|pos| (pos, 16)));
    fields.extend(recipe.size.map(|s| (s.pos, s.width)));
    fields.into_iter().all(|(pos, n)| {
        pos.offset(len)
            .is_some_and(|start| start.saturating_add(n) <= at || at + LEN <= start)
    })
}
