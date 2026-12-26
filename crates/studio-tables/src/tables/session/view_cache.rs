//! What a session's views keep between calls: the last few filtered, sorted row orders, and the search text of each
//! row of the list a word filter last read. Both are keyed by [`super::Session::revision`] and the label source's
//! `cache_key`, so an edit or other names build them again; the search texts only for the rows the edit changed.

use std::collections::HashSet;
use std::hash::Hasher;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::Step;
use crate::fb::{Table, Value, Vector};

/// How many orders are kept: the grid's, a Find's, the record editor's and a few the user goes back and forth between.
const ORDERS: usize = 8;

/// Everything a filtered, sorted row order depends on: the document, its code page (cell text), the list, the
/// filter, the sort keys and the labels (`None` source: no labels).
#[derive(Debug, PartialEq)]
pub(super) struct OrderKey {
    pub revision: u64,
    pub code_page: &'static str,
    pub path: Vec<Step>,
    pub filter: String,
    pub sort: Vec<(String, bool)>,
    pub labels: Option<u64>,
    /// What the table was last saved as, for a filter that asks which rows hold a change since then (`:edited`): a
    /// save changes that and not the revision. `None` for every other filter, whose order a save leaves as it is.
    pub saved: Option<(usize, usize, bool)>,
}

impl OrderKey {
    /// The same view but for its filter.
    fn beside(&self, other: &Self) -> bool {
        (
            self.revision,
            self.code_page,
            &self.path,
            &self.sort,
            self.labels,
        ) == (
            other.revision,
            other.code_page,
            &other.path,
            &other.sort,
            other.labels,
        )
    }
}

/// What the search texts of a list were built for; the revision is checked row by row ([`row_hash`]).
#[derive(Debug, PartialEq)]
pub(super) struct SearchKey {
    pub code_page: &'static str,
    pub path: Vec<Step>,
    pub labels: Option<u64>,
}

#[derive(Debug)]
struct SearchTexts {
    key: SearchKey,
    revision: u64,
    /// Per row: the hash of its values and its text.
    rows: Vec<(u64, Box<str>)>,
}

/// What the rows that hold a change since the last save were found for: the document, what it was last saved as
/// ([`OrderKey::saved`]) and the list.
#[derive(Debug, PartialEq)]
pub(super) struct ChangedKey {
    pub revision: u64,
    pub saved: (usize, usize, bool),
    pub path: Vec<Step>,
}

#[derive(Debug, Default)]
pub(super) struct ViewCache {
    /// Most recently used first.
    orders: Mutex<Vec<(OrderKey, Arc<Vec<usize>>)>>,
    search: Mutex<Option<SearchTexts>>,
    /// The rows of one list that hold a change since the last save, as last found (`:edited`).
    changed: Mutex<Option<(ChangedKey, Arc<HashSet<usize>>)>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ViewCache {
    /// The order kept for `key`, now the most recently used.
    pub fn order(&self, key: &OrderKey) -> Option<Arc<Vec<usize>>> {
        let mut orders = lock(&self.orders);
        let at = orders.iter().position(|(k, _)| k == key)?;
        let found = orders.remove(at);
        let order = found.1.clone();
        orders.insert(0, found);
        Some(order)
    }

    /// The shortest order kept for the view `key` with another filter that `narrower` says holds every row its own
    /// does.
    pub fn narrower(
        &self,
        key: &OrderKey,
        narrower: impl Fn(&str) -> bool,
    ) -> Option<Arc<Vec<usize>>> {
        let orders = lock(&self.orders);
        (orders.iter())
            .filter(|(k, _)| k.beside(key) && narrower(&k.filter))
            .map(|(_, order)| order)
            .min_by_key(|order| order.len())
            .cloned()
    }

    /// The rows kept for `key`, or those `find` gives, kept in their place. An error is kept nowhere.
    pub fn changed<E>(
        &self,
        key: ChangedKey,
        find: impl FnOnce() -> Result<HashSet<usize>, E>,
    ) -> Result<Arc<HashSet<usize>>, E> {
        if let Some((_, rows)) = lock(&self.changed).as_ref().filter(|(k, _)| *k == key) {
            return Ok(rows.clone());
        }
        let rows = Arc::new(find()?);
        *lock(&self.changed) = Some((key, rows.clone()));
        Ok(rows)
    }

    /// Keeps `order` for `key`, dropping orders of older revisions (never asked for again) and the least recently used.
    pub fn keep(&self, key: OrderKey, order: Arc<Vec<usize>>) {
        let mut orders = lock(&self.orders);
        orders.retain(|(k, _)| k.revision == key.revision && *k != key);
        orders.insert(0, (key, order));
        orders.truncate(ORDERS);
    }

    /// Runs `f` over the search texts of the `count` rows of the list `key` at `revision`. Texts kept for another
    /// revision are built again ([`text`]) only for the rows whose [`hash`] changed; for another list, code page,
    /// labels or row count, all of them.
    pub fn with_search<R>(
        &self,
        key: SearchKey,
        revision: u64,
        count: usize,
        hash: impl Fn(usize) -> u64 + Sync,
        text: impl Fn(usize) -> String + Sync,
        f: impl FnOnce(&[(u64, Box<str>)]) -> R,
    ) -> R {
        let mut search = lock(&self.search);
        let kept = search
            .take()
            .filter(|s| s.key == key && s.rows.len() == count);
        let rows = match kept {
            Some(s) if s.revision == revision => s.rows,
            Some(mut s) => {
                for (i, (row, now)) in s.rows.iter_mut().zip(each(count, &hash)).enumerate() {
                    if row.0 != now {
                        *row = (now, text(i).into());
                    }
                }
                s.rows
            }
            None => each(count, &|i| (hash(i), text(i).into_boxed_str())),
        };
        let out = f(&rows);
        *search = Some(SearchTexts {
            key,
            revision,
            rows,
        });
        out
    }
}

/// Lists shorter than this are worked through on the calling thread.
const PARALLEL_FROM: usize = 4096;
/// The most threads a list is worked through on.
const THREADS: usize = 8;

/// `f` of each index below `count`, in order; a long list is split over several threads.
fn each<T: Send>(count: usize, f: &(impl Fn(usize) -> T + Sync)) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(THREADS));
    if count < PARALLEL_FROM || threads < 2 {
        return (0..count).map(f).collect();
    }
    let chunk = count.div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..count)
            .step_by(chunk)
            .map(|from| {
                scope.spawn(move || (from..count.min(from + chunk)).map(f).collect::<Vec<T>>())
            })
            .collect();
        let mut all = Vec::with_capacity(count);
        for part in parts {
            all.extend(part.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        all
    })
}

/// A fast 64-bit hash of a row's values (FxHash's mix): equal rows hash alike. Not of `origin`, `made_from` or
/// `copied_from`, which no cell shows.
/// shortcut: a 64-bit hash can collide, leaving one row's search text stale until it changes again; compare the rows
/// themselves if that is ever seen.
pub(super) fn row_hash(row: &Table) -> u64 {
    let mut h = Fx(0);
    table(&mut h, row);
    h.finish()
}

fn table(h: &mut Fx, t: &Table) {
    h.write_usize(t.object);
    for field in &t.fields {
        match field {
            None => h.write_u8(0),
            Some(v) => value(h, v),
        }
    }
}

fn value(h: &mut Fx, v: &Value) {
    match v {
        Value::Scalar(s) => {
            h.write_u8(1);
            h.write_u64(s.bits);
        }
        Value::String(b) => {
            h.write_u8(2);
            h.write(b);
        }
        Value::Struct(b) => {
            h.write_u8(3);
            h.write(b);
        }
        Value::Table(t) => {
            h.write_u8(4);
            table(h, t);
        }
        Value::Vector(Vector::Scalars { bytes, .. } | Vector::Structs { bytes, .. }) => {
            h.write_u8(5);
            h.write(bytes);
        }
        Value::Vector(Vector::Strings { items, .. }) => {
            h.write_u8(6);
            h.write_usize(items.len());
            items.iter().for_each(|s| h.write(s));
        }
        Value::Vector(Vector::Tables(rows)) => {
            h.write_u8(7);
            h.write_usize(rows.len());
            rows.iter().for_each(|t| table(h, t));
        }
    }
}

struct Fx(u64);

impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        self.write_usize(bytes.len());
        let (words, rest) = bytes.as_chunks::<8>();
        for w in words {
            self.write_u64(u64::from_le_bytes(*w));
        }
        let mut w = [0; 8];
        w[..rest.len()].copy_from_slice(rest);
        self.write_u64(u64::from_le_bytes(w));
    }

    fn write_u8(&mut self, n: u8) {
        self.write_u64(u64::from(n));
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}
