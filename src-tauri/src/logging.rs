//! Structured logging: `tracing` events go to stderr and to the UI's log panel, and the last few hundred are kept so a
//! panel that opens late can catch up. Callers must never put key bytes in a field.
//!
//! The UI gets its records in batches (event `log-events`, an array), at most one every [`FLUSH_INTERVAL`], so a burst
//! of tracing events reaches the WebView as a few events instead of one per record. A batch carries at most
//! [`BATCH_QUIET`] info, debug and trace records; the rest of a burst are counted in one line of the batch ([`Outbox`]).
//! Warn and error records are always sent. stderr gets every record.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;

const KEEP: usize = 500;

/// How often, at most, a batch of records is sent to the UI.
const FLUSH_INTERVAL: Duration = Duration::from_millis(100);

/// The info, debug and trace records one batch carries at most; the rest are counted in one line of the batch.
const BATCH_QUIET: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRecord {
    /// Counts up from 0 in logging order: the UI keys its lines by it and drops a batch's records that `logs_recent`
    /// already gave it.
    pub seq: u64,
    pub timestamp_ms: u64,
    pub level: &'static str,
    pub target: String,
    pub message: String,
}

/// The records sent to the UI (or, before it exists, logged), the last [`KEEP`].
static RECENT: Mutex<VecDeque<LogRecord>> = Mutex::new(VecDeque::new());
/// Set once the batch sender runs: records then go to [`OUTBOX`].
static APP: OnceLock<AppHandle> = OnceLock::new();
/// The records waiting for the next batch.
static OUTBOX: Mutex<Outbox> = Mutex::new(Outbox::new());
/// Wakes the batch sender when a record arrives in an empty outbox.
static WAKE: Condvar = Condvar::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Adds `records` to [`RECENT`], keeping the last [`KEEP`].
fn keep(recent: &mut VecDeque<LogRecord>, records: impl IntoIterator<Item = LogRecord>) {
    for record in records {
        if recent.len() == KEEP {
            recent.pop_front();
        }
        recent.push_back(record);
    }
}

/// The records waiting for the next batch to the UI, in arrival order. Of the info, debug and trace records, a batch
/// carries the first [`BATCH_QUIET`] and counts the rest; warn and error records are all kept.
#[derive(Debug)]
struct Outbox {
    pending: Vec<LogRecord>,
    /// The info, debug and trace records in `pending`.
    quiet: usize,
    /// The info, debug and trace records left out of this batch.
    dropped: usize,
    /// The next record's [`LogRecord::seq`].
    next_seq: u64,
}

impl Outbox {
    const fn new() -> Self {
        Self {
            pending: Vec::new(),
            quiet: 0,
            dropped: 0,
            next_seq: 0,
        }
    }

    /// A new record's [`LogRecord::seq`]: taken with the outbox locked, so records are queued in `seq` order.
    fn next_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        seq
    }

    fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.dropped == 0
    }

    /// Queues `record`. Returns whether the outbox was empty (the batch sender is then woken).
    fn push(&mut self, record: LogRecord) -> bool {
        let was_empty = self.is_empty();
        if !matches!(record.level, "warn" | "error") {
            if self.quiet == BATCH_QUIET {
                self.dropped += 1;
                return was_empty;
            }
            self.quiet += 1;
        }
        self.pending.push(record);
        was_empty
    }

    /// The batch to send now: the pending records, then (when some were left out) one info line counting them, stamped
    /// `now_ms`. The outbox is empty afterwards.
    fn take(&mut self, now_ms: u64) -> Vec<LogRecord> {
        let mut batch = std::mem::take(&mut self.pending);
        if self.dropped > 0 {
            batch.push(LogRecord {
                seq: self.next_seq(),
                timestamp_ms: now_ms,
                level: "info",
                target: module_path!().to_owned(),
                message: format!(
                    "… {} more info/debug lines are not shown here: too many at once",
                    self.dropped
                ),
            });
        }
        self.quiet = 0;
        self.dropped = 0;
        batch
    }
}

/// The batch sender: waits for a record, lets a batch gather for [`FLUSH_INTERVAL`], then keeps it in [`RECENT`] and
/// sends it. No lock is held while sending (sending may log, and `logs_recent` takes [`RECENT`] on the main thread); a
/// panel that catches up meanwhile may get a batch both from `logs_recent` and as an event, and drops the copy by
/// [`LogRecord::seq`].
fn send_batches(app: &AppHandle) {
    loop {
        {
            let mut outbox = lock(&OUTBOX);
            while outbox.is_empty() {
                outbox = WAKE.wait(outbox).unwrap_or_else(PoisonError::into_inner);
            }
        }
        std::thread::sleep(FLUSH_INTERVAL);
        let batch = lock(&OUTBOX).take(now_ms());
        if batch.is_empty() {
            continue;
        }
        keep(&mut lock(&RECENT), batch.iter().cloned());
        let _ = app.emit("log-events", &batch);
    }
}

struct UiLayer;

#[derive(Default)]
struct MessageVisitor {
    message: String,
    fields: Vec<String>,
}

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            self.fields.push(format!("{}={value:?}", field.name()));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_owned();
        } else {
            self.fields.push(format!("{}={value}", field.name()));
        }
    }
}

impl<S: Subscriber> Layer<S> for UiLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        let mut message = visitor.message;
        if !visitor.fields.is_empty() {
            message = format!("{message}  {}", visitor.fields.join(" "));
        }
        let level = match *event.metadata().level() {
            Level::ERROR => "error",
            Level::WARN => "warn",
            Level::INFO => "info",
            Level::DEBUG => "debug",
            Level::TRACE => "trace",
        };
        let mut outbox = lock(&OUTBOX);
        let record = LogRecord {
            seq: outbox.next_seq(),
            timestamp_ms: now_ms(),
            level,
            target: event.metadata().target().to_owned(),
            message,
        };
        if APP.get().is_some() {
            if outbox.push(record) {
                WAKE.notify_one();
            }
        } else {
            // Before the UI exists: kept for its first `logs_recent`.
            drop(outbox);
            keep(&mut lock(&RECENT), [record]);
        }
    }
}

/// Installs the subscriber. Call once at startup.
pub fn init() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,data_studio_lib=debug"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .with(UiLayer)
        .try_init();
}

/// Starts sending records to the UI once the app exists. Without the sender thread, records stay in [`RECENT`] only.
pub fn attach(app: AppHandle) {
    let sender = app.clone();
    let started = std::thread::Builder::new()
        .name("log-events".into())
        .spawn(move || send_batches(&sender));
    match started {
        Ok(_) => {
            let _ = APP.set(app);
        }
        Err(e) => tracing::warn!("log: the Output panel gets no new lines: {e}"),
    }
}

pub fn recent() -> Vec<LogRecord> {
    lock(&RECENT).iter().cloned().collect()
}

/// Tests: `f`'s answer and what it logged, as text without colours (threads that log where their caller logs too).
#[cfg(test)]
pub(crate) fn captured<T>(f: impl FnOnce() -> T) -> (T, String) {
    use std::sync::Arc;
    struct Writer(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Writer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            lock(&self.0).extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    // While it is the only dispatcher registered, tracing-core 0.1 asks only the calling thread's for a new place in the
    // code (`Rebuilder::JustOne`): one another test's thread reaches first is then never logged here. A second one,
    // registered first, keeps every thread asking all of them.
    let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
    let log = Arc::new(Mutex::new(Vec::new()));
    let to = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(Level::TRACE)
        .with_ansi(false)
        .with_writer(move || Writer(to.clone()))
        .finish();
    let answer = tracing::subscriber::with_default(subscriber, f);
    let text = String::from_utf8_lossy(&lock(&log)).into_owned();
    (answer, text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn hit(by: &str) {
        tracing::info!("a line first logged by another thread, then by {by}");
    }

    /// S8: [`captured`] keeps a line whose place in the code another test's thread, logging nowhere, reached first. With
    /// only one dispatcher registered, tracing-core 0.1 asks only that thread's (`Rebuilder::JustOne`) and caches the
    /// place as never logged (the full run's `a_stop_is_marked_in_the_output` lost its lines so).
    #[test]
    fn a_capture_keeps_a_line_another_thread_reached_first() {
        let ((), log) = captured(|| {
            std::thread::spawn(|| hit("nobody")).join().unwrap();
            hit("the capture");
        });
        assert!(log.contains("then by the capture"), "{log:?}");
    }

    fn record(level: &'static str, message: String) -> LogRecord {
        LogRecord {
            seq: 0,
            timestamp_ms: 1,
            level,
            target: "data_studio_lib::packages".to_owned(),
            message,
        }
    }

    /// A burst of 43,030 debug records with warnings and an error among them: one batch carries the first
    /// [`BATCH_QUIET`] debug records, every warning and error in order, and one line counting the rest.
    #[test]
    fn a_burst_is_one_bounded_batch_that_keeps_every_warning_and_error() {
        let mut outbox = Outbox::new();
        let mut woke = 0;
        let mut loud = Vec::new();
        for i in 0..43_030 {
            let r = if i % 5_000 == 4_999 {
                record("warn", format!("warning {i}"))
            } else {
                record("debug", format!("duplicate {i}"))
            };
            if r.level == "warn" {
                loud.push(r.clone());
            }
            woke += usize::from(outbox.push(r));
        }
        let error = record("error", "the last one".to_owned());
        loud.push(error.clone());
        woke += usize::from(outbox.push(error));
        assert_eq!(woke, 1, "the sender is woken once per batch");

        let batch = outbox.take(7);
        assert!(outbox.is_empty());
        let debug = 43_030 - (loud.len() - 1);
        assert_eq!(
            batch.len(),
            BATCH_QUIET + loud.len() + 1,
            "{} records",
            batch.len()
        );
        let kept_loud: Vec<&LogRecord> = batch
            .iter()
            .filter(|r| matches!(r.level, "warn" | "error"))
            .collect();
        assert_eq!(kept_loud, loud.iter().collect::<Vec<_>>());
        assert_eq!(
            batch.iter().filter(|r| r.level == "debug").count(),
            BATCH_QUIET
        );
        assert_eq!(batch[0].message, "duplicate 0");
        let last = batch.last().unwrap();
        assert_eq!((last.level, last.timestamp_ms), ("info", 7));
        assert_eq!(
            last.message,
            format!(
                "… {} more info/debug lines are not shown here: too many at once",
                debug - BATCH_QUIET
            )
        );

        // The next batch starts afresh.
        assert!(outbox.take(8).is_empty());
        assert!(outbox.push(record("info", "next".to_owned())));
        assert_eq!(outbox.take(9), [record("info", "next".to_owned())]);
    }

    /// A batch within the cap is sent as it came, with no counting line.
    #[test]
    fn a_small_batch_is_sent_as_it_came() {
        let mut outbox = Outbox::new();
        let records: Vec<LogRecord> = (0..BATCH_QUIET)
            .map(|i| {
                record(
                    if i % 2 == 0 { "info" } else { "trace" },
                    format!("line {i}"),
                )
            })
            .collect();
        for r in &records {
            outbox.push(r.clone());
        }
        assert_eq!(outbox.take(1), records);
    }

    /// Only the last [`KEEP`] records are kept for a panel that opens late.
    #[test]
    fn recent_keeps_the_last_records() {
        let mut recent = VecDeque::new();
        keep(
            &mut recent,
            (0..KEEP + 20).map(|i| record("info", format!("line {i}"))),
        );
        assert_eq!(recent.len(), KEEP);
        assert_eq!(recent[0].message, "line 20");
    }
}
