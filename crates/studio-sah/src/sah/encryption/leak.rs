//! A save's backstop: no key byte string it held is written out in clear. Only a save builds one (an open, and the
//! open that checks a save, never do). Two kinds of value are kept, as hashed windows under keys drawn fresh for the
//! run, so the sets hold no key bytes and nothing outside the run can test guesses against them:
//! - direct: a role's own bytes, and the key a key-exposing layer combines with the data (a keyed bytewise layer, a
//!   script's roles). A recipe that exposes its keys saves only when its owner allows key writes
//!   ([`super::doc::RecipeDoc::exposes_keys`]); then these may show, and the save says so.
//! - derived: what a one-way step made (a hash, HMAC, KDF, unwrap or decrypt), a cipher's key, a MAC's key, a key
//!   check's key. These never show: not in any 8 bytes of the output, nor in any 4 bytes of a field a save writes anew
//!   (an IV, nonce, salt, tag, MAC or key check). Pieces shorter than a window (8 bytes in the output, 4 in a field),
//!   and windows of one byte value throughout, are not matched.
//! - keys: the final keys of cipher layers, MACs and key checks, kept apart too: a key-exposing layer's key taken out
//!   of `derived` ([`Taint::add_exposed`]) is never taken out of these, so a cipher's key shows only where the recipe
//!   states it (its key check, [`Taint::key_check`]).
//!
//! Key bytes are at most [`super::doc::MAX_KEY_BYTES`] (a key file, a key step's result), so no one value is hashed
//! past that.
//!
//! Values a key is only joined with public bytes to make (an append of a salt) are not kept: they would match the
//! salt the file keeps. A step's bytes carry a role's by data flow ([`super::steps::secret_after`]).
//!
//! Not caught: a script layer, its primitives at hand, can write a digest of a role it is given (or anything else made
//! from it) in a form neither set holds. A script with roles is key-exposing, so it saves only when its owner allowed
//! both scripts and key writes for the recipe.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

use zeroize::Zeroizing;

/// Bytes in a window: a secret's run of this many shown in the output counts as shown. Any 8 bytes of the output
/// match a given window by chance about once in 2^64, so a false refusal is far less likely than a disk error.
const WINDOW: usize = 8;
/// Bytes in a window checked only over the fields a save writes anew: a 4 to 7 byte key check or IV piece.
const SHORT: usize = 4;
/// Windows a save may keep in all: past this it is refused, not left unchecked.
pub(crate) const MAX_WINDOWS: usize = 1 << 20;
/// Bytes of fields written anew a save may keep to check.
const MAX_FIELD_BYTES: usize = 1 << 20;

/// What a value is to the check ([`self`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Direct,
    Derived,
    /// A cipher layer's, MAC's or key check's own key: derived, and never taken out by [`Taint::add_exposed`].
    Key,
}

/// Distinct exposed keys remembered, so one met again (each range of a partial layer) is not hashed again.
const MAX_EXPOSED_SEEN: usize = 256;

/// Where a key check lies in the output, and its bytes as written.
type Check = (std::ops::Range<usize>, Zeroizing<Vec<u8>>);

/// The hashed windows of the key values one save held.
pub(crate) struct Taint {
    on: bool,
    keys: RandomState,
    direct: RefCell<HashSet<u64>>,
    derived: RefCell<HashSet<u64>>,
    short: RefCell<HashSet<u64>>,
    /// The windows (8 and 4 bytes) of [`Kind::Key`] values.
    pinned: RefCell<HashSet<u64>>,
    pinned_short: RefCell<HashSet<u64>>,
    /// The exposed keys met so far, each as one keyed hash of all its bytes.
    exposed_seen: RefCell<HashSet<u64>>,
    /// Bytes of the fields written anew, to check against `short`.
    fields: RefCell<Zeroizing<Vec<u8>>>,
    /// Where each field ends in `fields` (a window never spans two), and its unchanged bytes before and after.
    ends: RefCell<Vec<(usize, usize, usize)>>,
    /// The roles kept so far, by where their bytes lie and how many: a role used again is not hashed again.
    roles: RefCell<Vec<(usize, usize)>>,
    /// Whether the recipe's key check, as it states it, is a derived key's ([`Self::key_check`]).
    published: Cell<bool>,
    /// Where the key check lies in the output, and its bytes as written: a field like any other unless published.
    check: RefCell<Option<Check>>,
    /// Windows kept in all three sets.
    total: Cell<usize>,
    /// Why it stopped keeping (its bounds or the save's budget): the save is then refused.
    over: Cell<Option<&'static str>>,
}

const TOO_MANY_KEYS: &str = "its key steps make more key bytes than a save can check";
const TOO_MANY_FIELDS: &str =
    "it writes more fields anew (IVs, salts, tags, key checks) than a save can check";
const TOO_MUCH_WORK: &str = "checking its key bytes is more work than a save may take";

/// Whether a window is one byte value throughout: a zero key would otherwise refuse every run of zeros.
fn flat(w: &[u8]) -> bool {
    w.iter().all(|&b| b == w[0])
}

impl Taint {
    /// One that keeps nothing: an open's.
    pub(crate) fn off() -> Self {
        Self::with(false)
    }

    /// One that keeps every value: a save's.
    pub(crate) fn on() -> Self {
        Self::with(true)
    }

    fn with(on: bool) -> Self {
        Self {
            on,
            keys: RandomState::new(),
            direct: RefCell::default(),
            derived: RefCell::default(),
            short: RefCell::default(),
            pinned: RefCell::default(),
            pinned_short: RefCell::default(),
            exposed_seen: RefCell::default(),
            fields: RefCell::default(),
            ends: RefCell::default(),
            roles: RefCell::default(),
            published: Cell::new(false),
            check: RefCell::default(),
            total: Cell::new(0),
            over: Cell::new(None),
        }
    }

    /// Whether it keeps anything.
    pub(crate) fn is_on(&self) -> bool {
        self.on
    }

    /// A role's own bytes (`bytes`, where the context holds them), as direct: once a save, however often it is used.
    pub(crate) fn add_role(&self, bytes: &[u8]) {
        let id = (bytes.as_ptr() as usize, bytes.len());
        if !self.on || self.roles.borrow().contains(&id) {
            return;
        }
        if self.too_long(bytes) {
            return;
        }
        self.roles.borrow_mut().push(id);
        self.add(bytes, Kind::Direct);
    }

    /// Whether `key` is longer than any key a recipe holds ([`super::doc::MAX_KEY_BYTES`]): if so the save is refused.
    fn too_long(&self, key: &[u8]) -> bool {
        let long = key.len() > super::doc::MAX_KEY_BYTES;
        if long && self.over.get().is_none() {
            self.over.set(Some(TOO_MANY_KEYS));
        }
        long
    }

    /// `secret`'s windows, as it lies and as it would repeat (a xor by it over zeros writes it cycled from any
    /// phase): a 4-byte `de ad be ef` gives `de ad be ef de ad be ef` and its turns.
    pub(crate) fn add(&self, secret: &[u8], kind: Kind) {
        if !self.on || secret.is_empty() || self.over.get().is_some() {
            return;
        }
        // Its work is the save's: each byte hashed in two windows (and two short ones) is charged as a step's is.
        if super::budget::charge((secret.len() / 2 + 1) as u64).is_err() {
            self.over.set(Some(TOO_MUCH_WORK));
            return;
        }
        #[cfg(test)]
        ADDS.with(|n| n.set(n.get() + 1));
        let mut cycled = Zeroizing::new(Vec::with_capacity(secret.len() + WINDOW - 1));
        cycled.extend(secret.iter().cycle().take(secret.len() + WINDOW - 1));
        let short = &cycled[..secret.len() + SHORT - 1];
        if kind == Kind::Direct {
            self.insert(&self.direct, &cycled, WINDOW);
            return;
        }
        self.insert(&self.derived, &cycled, WINDOW);
        self.insert(&self.short, short, SHORT);
        if kind == Kind::Key {
            self.insert(&self.pinned, &cycled, WINDOW);
            self.insert(&self.pinned_short, short, SHORT);
        }
    }

    /// The key a key-exposing layer combines with the data (the last value of its key steps): direct, and no longer
    /// derived though a one-way step made it, as the layer writes it by its nature; the steps' other values stay
    /// derived.
    pub(crate) fn add_exposed(&self, key: &[u8]) {
        if !self.on || key.is_empty() || self.over.get().is_some() || self.too_long(key) {
            return;
        }
        // One met before (a memoised key, each range of a partial layer) is done already.
        let id = self.keys.hash_one(key);
        if self.exposed_seen.borrow().contains(&id) {
            return;
        }
        // Kept first, charged; the taking out charged as much: past the budget, nothing more is done.
        self.add(key, Kind::Direct);
        if self.over.get().is_some() {
            return;
        }
        if super::budget::charge((key.len() / 2 + 1) as u64).is_err() {
            self.over.set(Some(TOO_MUCH_WORK));
            return;
        }
        let mut seen = self.exposed_seen.borrow_mut();
        if seen.len() < MAX_EXPOSED_SEEN {
            seen.insert(id);
        }
        drop(seen);
        let mut cycled = Zeroizing::new(Vec::<u8>::with_capacity(key.len() + WINDOW - 1));
        cycled.extend(key.iter().cycle().take(key.len() + WINDOW - 1));
        for (set, n) in [(&self.derived, WINDOW), (&self.short, SHORT)] {
            let mut set = set.borrow_mut();
            for w in cycled.windows(n) {
                set.remove(&self.keys.hash_one(w));
            }
        }
    }

    fn insert(&self, set: &RefCell<HashSet<u64>>, bytes: &[u8], n: usize) {
        let mut set = set.borrow_mut();
        for w in bytes.windows(n).filter(|w| !flat(w)) {
            if self.total.get() >= MAX_WINDOWS {
                self.over.set(Some(TOO_MANY_KEYS));
                return;
            }
            if set.insert(self.keys.hash_one(w)) {
                self.total.set(self.total.get() + 1);
            }
        }
    }

    /// A field a save writes anew (an IV, salt, tag, MAC, key check): its 4-byte windows are checked too.
    pub(crate) fn field(&self, bytes: &[u8]) {
        self.field_edged(bytes, 0, 0);
    }

    /// A field written anew whose first `lead` and last `trail` bytes are unchanged ones beside it.
    pub(crate) fn field_edged(&self, bytes: &[u8], lead: usize, trail: usize) {
        if !self.on || bytes.is_empty() {
            return;
        }
        let mut fields = self.fields.borrow_mut();
        let len = fields.len().saturating_add(bytes.len());
        if len > MAX_FIELD_BYTES {
            self.over.set(Some(TOO_MANY_FIELDS));
            return;
        }
        // Grown into a new buffer, so the old one is wiped as it goes (a Vec's own growth would leave it unwiped).
        if len > fields.capacity() {
            let mut grown =
                Zeroizing::new(Vec::with_capacity(len.max(fields.capacity() * 2).max(256)));
            grown.extend_from_slice(&fields);
            *fields = grown;
        }
        fields.extend_from_slice(bytes);
        self.ends.borrow_mut().push((fields.len(), lead, trail));
    }

    /// Why a save that would write `out` is refused by the values kept, if it is: `direct` too when its key writes
    /// are not allowed. A published key check ([`Self::is_published`]) is the recipe's own statement, allowed by its
    /// caller: its bytes are left out; any other derived value shown anywhere still refuses.
    pub(crate) fn refusal(&self, out: &[u8], direct: bool) -> Option<String> {
        if let Some(why) = self.over.get() {
            return Some(format!(
                "{why}, so nothing was written; it still opens, read only"
            ));
        }
        let check = self.check.borrow();
        let published = self.published.get();
        let mut blanked = None;
        if published && let Some((at, _)) = check.as_ref() {
            let mut copy = Zeroizing::new(out.to_vec());
            if let Some(b) = copy.get_mut(at.clone()) {
                b.fill(0);
            }
            blanked = Some(copy);
        }
        let scanned = blanked.as_deref().map_or(out, |b| &b[..]);
        let check_shows = !published && check.as_ref().is_some_and(|(_, b)| self.short_found(b));
        let shown = found(&self.keys, &self.derived.borrow(), scanned, WINDOW)
            || found(&self.keys, &self.pinned.borrow(), scanned, WINDOW)
            || check_shows
            || self.field_shows()
            || (direct && self.shows_direct(out));
        shown.then(|| {
            "it would write key bytes into data.sah in clear (a key file's bytes, or a key its recipe derives: a cipher's, a MAC's, a key check's, a hash's or KDF's result) where no layer of its recipe states them, so nothing was written; it still opens, read only"
                .to_string()
        })
    }

    /// The recipe's key check: `whole` as computed, `written` the bytes of it the save writes at `at`. When 8 bytes of
    /// `whole` are a derived key's, the recipe publishes that key by its own statement, however short it cuts it.
    pub(crate) fn key_check(&self, whole: &[u8], at: std::ops::Range<usize>, written: &[u8]) {
        if !self.on {
            return;
        }
        if found(&self.keys, &self.derived.borrow(), whole, WINDOW)
            || found(&self.keys, &self.pinned.borrow(), whole, WINDOW)
        {
            self.published.set(true);
        }
        *self.check.borrow_mut() = Some((at, Zeroizing::new(written.to_vec())));
    }

    /// Whether the recipe's key check publishes a derived key ([`Self::key_check`]).
    pub(crate) fn is_published(&self) -> bool {
        self.published.get()
    }

    /// Whether `out` holds 8 bytes of any value kept: a role's, a derived key's, a pinned key's.
    pub(crate) fn shows_any(&self, out: &[u8]) -> bool {
        found(&self.keys, &self.direct.borrow(), out, WINDOW)
            || found(&self.keys, &self.derived.borrow(), out, WINDOW)
            || found(&self.keys, &self.pinned.borrow(), out, WINDOW)
    }

    /// Whether `out` holds 8 bytes of a direct value.
    pub(crate) fn shows_direct(&self, out: &[u8]) -> bool {
        found(&self.keys, &self.direct.borrow(), out, WINDOW)
    }

    fn field_shows(&self) -> bool {
        let fields = self.fields.borrow();
        let check = self.check.borrow();
        let stated = check.as_ref().filter(|_| self.published.get());
        let mut start = 0;
        self.ends.borrow().iter().any(|&(end, lead, trail)| {
            let f = &fields[start..end];
            start = end;
            self.short_found(stated.map_or(f, |(_, c)| unstated(f, lead, trail, c)))
        })
    }

    /// Whether 4 bytes of `field` are a derived value's or a key's.
    fn short_found(&self, field: &[u8]) -> bool {
        found(&self.keys, &self.short.borrow(), field, SHORT)
            || found(&self.keys, &self.pinned_short.borrow(), field, SHORT)
    }
}

/// `field` without an unchanged edge that is the recipe's published key check: a field written anew beside the check
/// takes up to 3 of its bytes as an edge, and a window over both would match the key's cycled windows by one random
/// byte in 256. An edge that is not the check is the same bytes by chance only (one in 256 a byte).
fn unstated<'a>(field: &'a [u8], lead: usize, trail: usize, check: &[u8]) -> &'a [u8] {
    if check.is_empty() {
        return field;
    }
    let mut f = field;
    let t = trail.min(f.len());
    if t > 0 && f[f.len() - t..].starts_with(&check[..t.min(check.len())]) {
        f = &f[..f.len() - t];
    }
    let l = lead.min(f.len());
    if l > 0 && f[..l].ends_with(&check[check.len() - l.min(check.len())..]) {
        f = &f[l..];
    }
    f
}

#[cfg(test)]
thread_local! {
    /// How many values a save kept, for the tests: an open keeps none.
    pub(crate) static ADDS: Cell<usize> = const { Cell::new(0) };
}

/// Whether any `n`-byte window of `out` is in `set`.
fn found(keys: &RandomState, set: &HashSet<u64>, out: &[u8], n: usize) -> bool {
    !set.is_empty()
        && out
            .windows(n)
            .any(|w| !flat(w) && set.contains(&keys.hash_one(w)))
}

impl Drop for Taint {
    /// The hashes are of key bytes: cleared, and the keys they were made under replaced.
    fn drop(&mut self) {
        for s in [
            &self.direct,
            &self.derived,
            &self.short,
            &self.pinned,
            &self.pinned_short,
            &self.exposed_seen,
        ] {
            let mut s = s.borrow_mut();
            s.clear();
            s.shrink_to_fit();
        }
        self.keys = RandomState::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_bytes_of_a_secret_are_found_and_seven_are_not() {
        let t = Taint::on();
        let secret: Vec<u8> = (10u8..42).collect();
        t.add(&secret, Kind::Direct);
        let mut out = vec![0u8; 100];
        out[50..57].copy_from_slice(&secret[3..10]);
        assert!(!t.shows_direct(&out));
        out[50..58].copy_from_slice(&secret[3..11]);
        assert!(t.shows_direct(&out));
    }

    #[test]
    fn a_short_secret_is_found_cycled_and_a_flat_one_never() {
        let t = Taint::on();
        t.add(&[0xde, 0xad, 0xbe, 0xef], Kind::Direct);
        assert!(t.shows_direct(&[0, 0xbe, 0xef, 0xde, 0xad, 0xbe, 0xef, 0xde, 0xad, 0]));
        assert!(!t.shows_direct(&[0xde, 0xad, 0xbe, 0xef, 0, 0, 0, 0]));
        let zero = Taint::on();
        zero.add(&[0; 32], Kind::Direct);
        assert!(!zero.shows_direct(&[0; 64]));
    }

    #[test]
    fn an_open_keeps_nothing() {
        let t = Taint::off();
        t.add(&[1, 2, 3, 4, 5, 6, 7, 8, 9], Kind::Derived);
        assert!(t.derived.borrow().is_empty() && t.short.borrow().is_empty());
        assert_eq!(t.refusal(&[1, 2, 3, 4, 5, 6, 7, 8, 9], true), None);
    }

    #[test]
    fn direct_is_skipped_when_key_writes_are_allowed_and_derived_never() {
        let t = Taint::on();
        let role: Vec<u8> = (1..=16).collect();
        let key: Vec<u8> = (100..=131).collect();
        t.add(&role, Kind::Direct);
        t.add(&key, Kind::Derived);
        assert!(t.refusal(&role, true).is_some());
        assert_eq!(t.refusal(&role, false), None);
        assert!(t.refusal(&key, false).is_some());
    }

    #[test]
    fn four_bytes_of_a_derived_key_in_a_field_are_found() {
        let t = Taint::on();
        let key: Vec<u8> = (100..=131).collect();
        t.add(&key, Kind::Derived);
        t.field(&[9, 9, 9, 9, 9, 9]);
        assert_eq!(t.refusal(&[], false), None);
        t.field(&key[5..9]);
        assert!(t.refusal(&[], false).is_some());
    }

    #[test]
    fn a_field_beside_a_published_key_check_is_not_matched_through_it() {
        let key: Vec<u8> = (100..=131).collect();
        // An IV whose last byte is the key's last, then 3 bytes of the published check (the key's first) as its edge:
        // the cycled window `131 100 101 102` once matched it, one save in 256.
        let mut iv = vec![9u8; 16];
        iv[15] = 131;
        iv.extend_from_slice(&key[..3]);
        for published in [true, false] {
            let t = Taint::on();
            t.add(&key, Kind::Derived);
            t.field_edged(&iv, 0, 3);
            let whole: &[u8] = if published { &key } else { &[7u8; 32] };
            t.key_check(whole, 16..20, &whole[..4]);
            assert_eq!(t.is_published(), published);
            // Unpublished, the key's bytes there are a leak.
            assert_eq!(t.field_shows(), !published, "{published}");
        }
        // An edge that is not the check still counts, and the key in the field itself still refuses.
        let t = Taint::on();
        t.add(&key, Kind::Derived);
        t.key_check(&key[4..], 16..20, &key[4..8]);
        assert!(t.is_published());
        t.field_edged(&iv, 0, 3);
        assert!(t.field_shows());
        let u = Taint::on();
        u.add(&key, Kind::Derived);
        u.key_check(&key, 16..20, &key[..4]);
        u.field_edged(&key[8..20], 3, 3);
        assert!(u.field_shows());
    }

    #[test]
    fn an_exposed_key_made_by_a_hash_is_direct_and_the_hash_before_a_take_too() {
        let t = Taint::on();
        let hash: Vec<u8> = (100..=131).collect();
        t.add(&hash, Kind::Derived);
        t.add_exposed(&hash[..16]);
        let written: Vec<u8> = hash[..16].iter().cycle().take(64).copied().collect();
        assert_eq!(t.refusal(&written, false), None);
        assert!(t.refusal(&written, true).is_some());
        // The rest of the hash is still derived.
        assert!(t.refusal(&hash[16..], false).is_some());
    }

    #[test]
    fn a_role_used_again_is_kept_once() {
        let t = Taint::on();
        let role: Vec<u8> = (1..=64).collect();
        let before = ADDS.with(Cell::get);
        for _ in 0..5 {
            t.add_role(&role);
        }
        assert_eq!(ADDS.with(Cell::get), before + 1);
        assert!(t.shows_direct(&role));
    }

    #[test]
    fn a_whole_value_that_is_a_derived_key_refuses_however_little_is_written() {
        let t = Taint::on();
        let key: Vec<u8> = (100..=131).collect();
        t.add(&key, Kind::Derived);
        t.key_check(&[7u8; 32], 0..1, &[7]);
        assert!(!t.is_published());
        t.key_check(&key, 0..1, &key[..1]);
        assert!(t.is_published());
        // Allowed, the check's bytes are left out; the key elsewhere still refuses.
        let mut out = vec![0u8; 64];
        out[..32].copy_from_slice(&key);
        t.key_check(&key, 0..32, &key);
        assert_eq!(t.refusal(&out, false), None);
        out[40..48].copy_from_slice(&key[..8]);
        assert!(t.refusal(&out, false).is_some());
    }

    #[test]
    fn past_its_cap_a_save_is_refused() {
        let t = Taint::on();
        let mut x = 7u32;
        let big: Vec<u8> = (0..(MAX_WINDOWS / 2 + 64))
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        // Derived keeps 8- and 4-byte windows: past the cap in all.
        for c in big.chunks(4096) {
            t.add(c, Kind::Derived);
        }
        assert!(t.total.get() <= MAX_WINDOWS);
        assert!(
            t.refusal(&[], false)
                .is_some_and(|r| r.contains("more key bytes"))
        );
    }

    #[test]
    fn an_exposed_key_met_again_is_not_hashed_again() {
        let t = Taint::on();
        let key: Vec<u8> = (1..=200).collect();
        let before = ADDS.with(Cell::get);
        for _ in 0..1000 {
            t.add_exposed(&key);
        }
        assert_eq!(ADDS.with(Cell::get), before + 1);
        assert!(t.shows_direct(&key));
    }

    #[test]
    fn an_exposed_key_never_frees_a_cipher_key() {
        let t = Taint::on();
        let key: Vec<u8> = (100..=131).collect();
        t.add(&key, Kind::Key);
        t.add_exposed(&key);
        assert!(t.refusal(&key, false).is_some());
        t.field(&key[3..7]);
        assert!(t.field_shows());
        // A hash only derived is freed, as before.
        let u = Taint::on();
        u.add(&key, Kind::Derived);
        u.add_exposed(&key);
        assert_eq!(u.refusal(&key, false), None);
    }

    #[test]
    fn a_key_longer_than_a_key_file_refuses_the_save() {
        let t = Taint::on();
        let long = vec![5u8; super::super::doc::MAX_KEY_BYTES + 1];
        t.add_exposed(&long);
        assert!(
            t.refusal(&[], false)
                .is_some_and(|r| r.contains("more key bytes"))
        );
        let u = Taint::on();
        u.add_role(&long);
        assert!(u.refusal(&[], false).is_some());
    }
}
