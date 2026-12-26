//! Turns at reading a client's tables whole.
//!
//! Find and "what uses this" read every open client's tables, one job a client, and the names of a client's records
//! are read the same way. With eleven clients open that was eleven sets of decoded tables side by side: 2.6 GB for a
//! few seconds, and afterwards the room of those tables stayed with the process around the little that is kept
//! (`docs/PERFORMANCE.md`, "Turns at reading"). At most [`AT_ONCE`] such readings run; the others wait their turn. One
//! client, or two or three, read as before.
//!
//! A reading takes its turn before any lock of its own, so whoever has a turn never waits for one who has none. A
//! thread that has a turn takes no second one: a reading inside a reading (the names a check shows) goes on.

use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

/// How many clients are read whole at a time. Measured with eleven clients in the release build: all at once reads
/// them in 2.1 s and takes 2.1 to 2.7 GB meanwhile; three at a time 4.6 s and 1.0 GB; two 6.2 s and 0.8 GB.
pub(crate) const AT_ONCE: usize = 3;

/// How often a waiting reading looks whether it is still wanted.
const LOOK: Duration = Duration::from_millis(25);

pub(crate) struct Turns {
    most: usize,
    taken: Mutex<usize>,
    freed: Condvar,
}

static TURNS: Turns = Turns::new(AT_ONCE);

thread_local! {
    /// Whether this thread has a turn.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// A turn, given back when it is dropped. It stays on the thread that took it.
pub(crate) struct Turn {
    /// `None`: the thread had a turn already, and this one gives nothing back.
    of: Option<&'static Turns>,
    here: PhantomData<*const ()>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let Some(turns) = self.of else {
            return;
        };
        HELD.with(|held| held.set(false));
        let mut taken = turns.taken.lock().unwrap_or_else(PoisonError::into_inner);
        *taken = taken.saturating_sub(1);
        turns.freed.notify_one();
    }
}

impl Turns {
    pub(crate) const fn new(most: usize) -> Self {
        Self {
            most,
            taken: Mutex::new(0),
            freed: Condvar::new(),
        }
    }

    /// Waits for a turn; `None` once `stop` says that the reading is not wanted any more.
    pub(crate) fn wait(&'static self, stop: &dyn Fn() -> bool) -> Option<Turn> {
        if HELD.with(Cell::get) {
            return Some(Turn {
                of: None,
                here: PhantomData,
            });
        }
        let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        while *taken >= self.most {
            if stop() {
                return None;
            }
            let waited = self.freed.wait_timeout(taken, LOOK);
            taken = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        *taken += 1;
        HELD.with(|held| held.set(true));
        Some(Turn {
            of: Some(self),
            here: PhantomData,
        })
    }
}

/// A turn at reading a client whole, waited for; `None` once `stop` says that the reading is not wanted any more.
pub(crate) fn wait(stop: &dyn Fn() -> bool) -> Option<Turn> {
    TURNS.wait(stop)
}

/// A turn at reading a client whole, waited for as long as it takes.
pub(crate) fn take() -> Turn {
    loop {
        if let Some(turn) = TURNS.wait(&|| false) {
            return turn;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;

    use super::*;

    fn turns(most: usize) -> &'static Turns {
        Box::leak(Box::new(Turns::new(most)))
    }

    #[test]
    fn no_more_readings_run_at_once_than_there_are_turns() {
        let turns = turns(3);
        let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let readers: Vec<_> = (0..12)
            .map(|_| {
                let (now, most) = (now.clone(), most.clone());
                thread::spawn(move || {
                    let _turn = turns.wait(&|| false).unwrap();
                    let at_once = now.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(at_once, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(20));
                    now.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        for reader in readers {
            reader.join().unwrap();
        }
        let most = most.load(Ordering::SeqCst);
        assert!((2..=3).contains(&most), "{most} at once");
        assert_eq!(*turns.taken.lock().unwrap(), 0);
    }

    #[test]
    fn a_reading_inside_a_reading_takes_no_second_turn() {
        let turns = turns(1);
        let outer = turns.wait(&|| false).unwrap();
        // With the one turn taken, a second wait on this thread would never end.
        let inner = turns.wait(&|| false).unwrap();
        assert_eq!(*turns.taken.lock().unwrap(), 1);
        drop(inner);
        assert_eq!(
            *turns.taken.lock().unwrap(),
            1,
            "the inner one gives nothing back"
        );
        drop(outer);
        assert_eq!(*turns.taken.lock().unwrap(), 0);
        // And the thread can take one again.
        drop(turns.wait(&|| false).unwrap());
        assert_eq!(*turns.taken.lock().unwrap(), 0);
    }

    #[test]
    fn a_reading_that_is_stopped_while_it_waits_takes_no_turn() {
        let turns = turns(1);
        let (taken, done) = (Arc::new(Barrier::new(2)), Arc::new(Barrier::new(2)));
        let holder = {
            let (taken, done) = (taken.clone(), done.clone());
            thread::spawn(move || {
                let _turn = turns.wait(&|| false).unwrap();
                taken.wait();
                done.wait();
            })
        };
        taken.wait();
        let stopped = AtomicBool::new(false);
        let asked = AtomicUsize::new(0);
        let stop = || {
            // Stopped at its second look: it did wait.
            stopped.store(asked.fetch_add(1, Ordering::SeqCst) >= 1, Ordering::SeqCst);
            stopped.load(Ordering::SeqCst)
        };
        assert!(turns.wait(&stop).is_none());
        assert_eq!(*turns.taken.lock().unwrap(), 1, "only the holder's");
        done.wait();
        holder.join().unwrap();
        assert_eq!(*turns.taken.lock().unwrap(), 0);
        assert!(turns.wait(&|| false).is_some());
    }

    #[test]
    fn a_reading_that_panics_gives_its_turn_back() {
        let turns = turns(1);
        let reader = thread::spawn(move || {
            let _turn = turns.wait(&|| false).unwrap();
            panic!("a reading that fails");
        });
        assert!(reader.join().is_err());
        assert_eq!(*turns.taken.lock().unwrap(), 0);
    }
}
