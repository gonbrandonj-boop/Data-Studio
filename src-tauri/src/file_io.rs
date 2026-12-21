//! Small file helpers the commands share: names and paths as shown, bounded reads, and writes that never overwrite.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use studio_formats::error::{in_use, io_words};

use crate::error::{CommandError, CommandResult};

/// The largest file a command reads whole.
const MAX_INPUT: u64 = 64 << 20;

pub(crate) fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(crate) fn read(path: &Path) -> CommandResult<Vec<u8>> {
    let io = |e: std::io::Error| io_error(&shown(path), &e);
    if std::fs::metadata(path).map_err(io)?.len() > MAX_INPUT {
        return Err(CommandError::new(
            "invalid_input",
            format!("{} is larger than 64 MiB", shown(path)),
        ));
    }
    std::fs::read(path).map_err(io)
}

/// A filesystem error on `shown` (a file as the user knows it), for the window: another program's hold is code
/// [`IN_USE`] in words that say what to do; any other is `io` in the system's words.
pub(crate) fn io_error(shown: &str, e: &std::io::Error) -> CommandError {
    let code = if in_use(e) { IN_USE } else { "io" };
    CommandError::new(code, io_words(shown, e))
}

/// The code of a refusal because another program holds the file (the game, the server, a spreadsheet).
pub(crate) const IN_USE: &str = "in_use";

/// A path without Windows' `\\?\`.
pub(crate) fn shown(path: &Path) -> String {
    let path = path.to_string_lossy();
    match path.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        },
        None => path.into_owned(),
    }
}

/// Creates `path` (refused when it exists), its folder if needed, and writes `bytes`; a failed write removes the new file.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> CommandResult<()> {
    use std::io::Write;
    let io = |e: std::io::Error| io_error(&shown(path), &e);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(io)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(io)?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        if let Err(gone) = std::fs::remove_file(path) {
            tracing::warn!(
                "{} could not be removed after a failed write: {gone}",
                path.display()
            );
        }
        return Err(io(e));
    }
    Ok(())
}

/// The bytes of a staged change.
pub(crate) fn read_source(path: &Path) -> CommandResult<Vec<u8>> {
    std::fs::read(path).map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
}

/// Today's UTC date, as files are named by it: `2026-01-31`.
pub(crate) fn today() -> String {
    let (y, m, d) = utc_today(SystemTime::now());
    format!("{y:04}-{m:02}-{d:02}")
}

/// What `of` gives for each of `items`, worked out on a few threads.
pub(crate) fn in_parallel<T: Sync, R: Send + Default + Clone>(
    items: &[T],
    of: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(4, |p| p.get().clamp(1, 8));
    let mut out = vec![R::default(); items.len()];
    std::thread::scope(|s| {
        let work = || {
            let mut done = Vec::new();
            while let Some((at, item)) = {
                let at = next.fetch_add(1, Ordering::Relaxed);
                items.get(at).map(|item| (at, item))
            } {
                done.push((at, of(item)));
            }
            done
        };
        let workers: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        for (at, result) in workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
        {
            out[at] = result;
        }
    });
    out
}

/// The UTC date of `now`: year, month, day.
pub(crate) fn utc_today(now: SystemTime) -> (u32, u32, u32) {
    let secs = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX / 2);
    // Days since 1970-01-01 to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let narrow = |v: i64| u32::try_from(v).unwrap_or(0);
    (narrow(y), narrow(m), narrow(d))
}
