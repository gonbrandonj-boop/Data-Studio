//! One open's (or save's) work in all, and what it keeps for its length: the RC4 states it keyed.
//!
//! Each piece a recipe runs (a chunk, a range of a partial layer) may set its cipher up again: a key derivation, an
//! RC4 drop, an RSA unwrap. Their work is charged here against one budget for the open, however the pieces nest, so no
//! recipe runs unbounded. An RC4 key's state after its drop is made once and cloned for each piece that uses that key.
//! Both are per thread and live while a [`super::steps::Run`] does (the outermost one's end forgets the states).

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use studio_crypt::hash::HashId;
use zeroize::Zeroizing;

/// The most work one open may do, in `studio_crypt::kdf`'s units of about 90 ns: about 5 s in a release build.
pub(crate) const OPEN_BUDGET: u64 = 60_000_000;
/// RC4 keystream bytes per unit of work.
const RC4_BYTES_PER_UNIT: u64 = 32;
/// The RC4 states kept at once.
const MAX_STATES: usize = 8;

/// An RC4 state: its S-box and its two indices.
#[derive(Clone)]
pub(crate) struct Rc4 {
    s: Zeroizing<[u8; 256]>,
    i: u8,
    j: u8,
}

impl Rc4 {
    /// RC4 keyed by `key` (1 to 256 bytes) with its first `drop` keystream bytes discarded.
    fn new(key: &[u8], drop: u64) -> Self {
        let mut s = Zeroizing::new([0u8; 256]);
        for (k, b) in s.iter_mut().enumerate() {
            *b = k as u8;
        }
        let mut j = 0u8;
        for k in 0..256 {
            j = j.wrapping_add(s[k]).wrapping_add(key[k % key.len()]);
            s.swap(k, usize::from(j));
        }
        let mut state = Self { s, i: 0, j: 0 };
        for _ in 0..drop {
            state.next();
        }
        state
    }

    fn next(&mut self) -> u8 {
        self.i = self.i.wrapping_add(1);
        self.j = self.j.wrapping_add(self.s[usize::from(self.i)]);
        self.s.swap(usize::from(self.i), usize::from(self.j));
        let t = self.s[usize::from(self.i)].wrapping_add(self.s[usize::from(self.j)]);
        self.s[usize::from(t)]
    }

    /// Its keystream xored into `data`.
    pub(crate) fn apply(mut self, data: &mut [u8]) {
        self.run(data);
    }

    /// Its keystream xored into `data`, the state moved past it (a reader that keeps states: `saf_chunk.rs`).
    pub(crate) fn run(&mut self, data: &mut [u8]) {
        for b in data {
            *b ^= self.next();
        }
    }

    /// The state moved past `n` keystream bytes.
    pub(crate) fn skip(&mut self, n: u64) {
        for _ in 0..n {
            self.next();
        }
    }
}

impl Drop for Rc4 {
    fn drop(&mut self) {
        // The S-box wipes itself; its indices say where the keystream stood.
        zeroize::Zeroize::zeroize(&mut self.i);
        zeroize::Zeroize::zeroize(&mut self.j);
    }
}

/// An open outside a [`super::steps::Run`] (a stated AES layout): charged and cached as a run is, while it lives.
pub struct Open;

impl Open {
    pub fn begin() -> Self {
        enter();
        Self
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        leave();
    }
}

/// Key bytes a recipe's step lists made, kept while its data.saf is open ([`super::saf::SafCrypt`]): a list that
/// reads nothing of its file, entry or name makes the same bytes for every entry, so each entry after the first takes
/// them from here, its KDF not run (nor charged) again. `Debug` shows how many, never a byte.
#[derive(Default)]
pub struct KeyCache(std::sync::Mutex<Vec<CachedKey>>);

/// A step list (by where it lies in its recipe, and whether the `key` role stands for none), the bytes it made, and
/// the keys it showed its run on the way (made again in each run that takes it, for that run's checks).
pub(crate) type CachedKey = (
    (usize, usize, bool),
    Zeroizing<Vec<u8>>,
    Vec<Zeroizing<Vec<u8>>>,
);

/// Key bytes a step list made, and the keys it showed its run on the way.
pub(crate) type Made = (Zeroizing<Vec<u8>>, Vec<Zeroizing<Vec<u8>>>);

/// The most step lists one data.saf's cache keeps.
const MAX_CACHED_KEYS: usize = 32;

impl KeyCache {
    pub(crate) fn get(&self, id: (usize, usize, bool)) -> Option<Made> {
        let kept = self.0.lock().ok()?;
        kept.iter()
            .find(|(i, _, _)| *i == id)
            .map(|(_, k, shown)| (k.clone(), shown.clone()))
    }

    pub(crate) fn keep(
        &self,
        id: (usize, usize, bool),
        key: &[u8],
        shown: Vec<Zeroizing<Vec<u8>>>,
    ) {
        if let Ok(mut kept) = self.0.lock()
            && kept.len() < MAX_CACHED_KEYS
            && !kept.iter().any(|(i, _, _)| *i == id)
        {
            kept.push((id, Zeroizing::new(key.to_vec()), shown));
        }
    }
}

impl std::fmt::Debug for KeyCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.0.lock().map_or(0, |k| k.len());
        write!(f, "KeyCache({n} kept)")
    }
}

/// An RC4 state kept: a digest of its key, its drop, the state.
type State = (Zeroizing<[u8; 32]>, u64, Rc4);

thread_local! {
    /// How many runs are alive, and the work done since the outermost began.
    static OPEN: Cell<(usize, u64)> = const { Cell::new((0, 0)) };
    /// When the open's scripts must have ended, set when its first one runs.
    static SCRIPTS_UNTIL: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    /// RC4 states by a digest of their key and their drop.
    static STATES: RefCell<Vec<State>> = const { RefCell::new(Vec::new()) };
    /// The flags that stop this thread's opens and saves, innermost last ([`cancel_scope`]).
    static CANCEL: RefCell<Vec<Arc<AtomicBool>>> = const { RefCell::new(Vec::new()) };
}

/// Why an open or save stopped when its owner cancelled it.
pub const CANCELLED: &str = "it was cancelled";

/// While held, every open and save on this thread (their key steps, KDFs, layers and data.saf passes) stops once
/// `flag` is set, with [`CANCELLED`]. Scopes nest: any of their flags stops them.
#[must_use = "the scope ends when dropped"]
pub struct CancelScope {
    _thread_bound: std::marker::PhantomData<*const ()>,
}

/// Opens a [`CancelScope`] on `flag`.
pub fn cancel_scope(flag: &Arc<AtomicBool>) -> CancelScope {
    CANCEL.with(|c| c.borrow_mut().push(Arc::clone(flag)));
    CancelScope {
        _thread_bound: std::marker::PhantomData,
    }
}

impl Drop for CancelScope {
    fn drop(&mut self) {
        CANCEL.with(|c| c.borrow_mut().pop());
    }
}

/// Whether a flag of this thread's [`CancelScope`]s is set.
pub(crate) fn cancelled() -> bool {
    CANCEL.with(|c| c.borrow().iter().any(|f| f.load(Ordering::Relaxed)))
}

/// Refused once cancelled.
pub(crate) fn not_cancelled() -> Result<(), String> {
    match cancelled() {
        true => Err(CANCELLED.into()),
        false => Ok(()),
    }
}

/// `f` with the KDF limits of [`super::kdf::LIMITS`], stopped by this thread's innermost cancel flag.
pub(crate) fn with_limits<R>(f: impl FnOnce(&studio_crypt::kdf::Limits<'_>) -> R) -> R {
    let flag = CANCEL.with(|c| c.borrow().last().cloned());
    match &flag {
        Some(flag) => f(&super::kdf::LIMITS.with_cancel(flag)),
        None => f(&super::kdf::LIMITS),
    }
}

/// A run begins: the outermost begins the open's count.
pub(crate) fn enter() {
    OPEN.with(|o| {
        let (depth, spent) = o.get();
        o.set((depth + 1, if depth == 0 { 0 } else { spent }));
        if depth == 0 {
            SCRIPTS_UNTIL.with(|s| s.set(None));
        }
    });
}

/// A run ends: the outermost's end forgets its RC4 states.
pub(crate) fn leave() {
    let depth = OPEN.with(|o| {
        let (depth, spent) = o.get();
        let depth = depth.saturating_sub(1);
        o.set((depth, spent));
        depth
    });
    if depth == 0 {
        STATES.with(|s| s.borrow_mut().clear());
    }
}

/// Whether a run is alive: outside one (a stated AES layout, a key search) nothing is charged or kept, those being
/// bounded by their own budgets.
fn in_run() -> bool {
    OPEN.with(|o| o.get().0 > 0)
}

/// `units` of work charged to the open; refused past its budget.
pub(crate) fn charge(units: u64) -> Result<(), String> {
    not_cancelled()?;
    OPEN.with(|o| {
        let (depth, spent) = o.get();
        if depth == 0 {
            return Ok(());
        }
        let spent = spent.saturating_add(units);
        o.set((depth, spent));
        match spent <= OPEN_BUDGET {
            true => Ok(()),
            false => Err(
                "it is more work to open than a recipe may take (each chunk or range keys its cipher again)"
                    .into(),
            ),
        }
    })
}

/// The wall time all of an open's scripts share (its reopen on a save included).
const SCRIPT_WALL: std::time::Duration = std::time::Duration::from_secs(30);

/// The time the open's scripts have left; none, refused.
pub(crate) fn script_time() -> Result<std::time::Duration, String> {
    // Outside an open (a deadline left from the last one is not this script's), a script has all of it.
    if !in_run() {
        return Ok(SCRIPT_WALL);
    }
    let now = std::time::Instant::now();
    let until = SCRIPTS_UNTIL.with(|s| {
        let u = s.get().unwrap_or(now + SCRIPT_WALL);
        s.set(Some(u));
        u
    });
    match until.checked_duration_since(now) {
        Some(left) if !left.is_zero() => Ok(left),
        _ => Err("its scripts have run as long as one open may".into()),
    }
}

/// The work of an RC4 drop.
pub(crate) fn rc4_work(drop: u64) -> u64 {
    drop / RC4_BYTES_PER_UNIT + 1
}

#[cfg(test)]
thread_local! {
    /// How many RC4 states an open keyed and dropped (not cloned from its cache), for the tests.
    pub(crate) static RC4_SETUPS: Cell<usize> = const { Cell::new(0) };
}

/// RC4 keyed by `key` past `drop` bytes: made once while the open lasts, charged when made.
pub(crate) fn rc4(key: &[u8], drop: u64) -> Result<Rc4, String> {
    if !(1..=256).contains(&key.len()) {
        return Err(format!("RC4 takes a 1 to 256-byte key, not {}", key.len()));
    }
    if drop > studio_crypt::stream::RC4_MAX_SKIP {
        return Err(format!(
            "RC4 drops at most {} bytes",
            studio_crypt::stream::RC4_MAX_SKIP
        ));
    }
    if !in_run() {
        return Ok(Rc4::new(key, drop));
    }
    let digest = Zeroizing::new(studio_crypt::hash::digest(HashId::Sha256, &[key]));
    let id = Zeroizing::new(<[u8; 32]>::try_from(&digest[..]).unwrap_or([0; 32]));
    if let Some(found) = STATES.with(|s| {
        s.borrow()
            .iter()
            .find(|(i, d, _)| **i == *id && *d == drop)
            .map(|(_, _, st)| st.clone())
    }) {
        return Ok(found);
    }
    charge(rc4_work(drop))?;
    #[cfg(test)]
    RC4_SETUPS.with(|n| n.set(n.get() + 1));
    let state = Rc4::new(key, drop);
    STATES.with(|s| {
        let mut s = s.borrow_mut();
        if s.len() >= MAX_STATES {
            s.remove(0);
        }
        s.push((id, drop, state.clone()));
    });
    Ok(state)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn an_opens_scripts_share_one_deadline() {
        // Outside an open, each script has the whole wall time.
        assert_eq!(script_time().unwrap(), SCRIPT_WALL);
        enter();
        let first = script_time().unwrap();
        SCRIPTS_UNTIL.with(|s| s.set(Some(std::time::Instant::now())));
        assert!(script_time().is_err(), "spent, the next script is refused");
        enter();
        assert!(script_time().is_err(), "a nested open shares it");
        leave();
        leave();
        enter();
        assert!(script_time().unwrap() >= first, "the next open begins anew");
        leave();
    }

    #[test]
    fn its_rc4_is_studio_crypts() {
        for (key, drop) in [
            (&b"Key"[..], 0u64),
            (&[7u8; 16][..], 3072),
            (&[1u8; 256][..], 1),
        ] {
            let mut ours = vec![0u8; 100];
            Rc4::new(key, drop).apply(&mut ours);
            let mut theirs = vec![0u8; 100];
            studio_crypt::stream::apply(
                key,
                &[],
                &studio_crypt::stream::StreamCipher::Rc4 { drop },
                0,
                &mut theirs,
            )
            .unwrap();
            assert_eq!(ours, theirs);
        }
    }

    #[test]
    fn an_open_past_its_budget_is_refused_and_the_next_begins_anew() {
        enter();
        assert!(charge(OPEN_BUDGET).is_ok());
        assert!(charge(1).is_err());
        leave();
        enter();
        assert!(charge(1).is_ok());
        leave();
    }
}
