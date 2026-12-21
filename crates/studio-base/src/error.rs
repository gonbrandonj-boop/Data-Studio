//! Error type shared by every format module.

use std::path::PathBuf;

/// Every failure a format operation can report. Messages name the file region involved where one is known.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// The input ended before a field could be read.
    #[error("{context}: truncated at offset {offset} (needed {needed} bytes, {available} left)")]
    Truncated {
        context: &'static str,
        offset: u64,
        needed: u64,
        available: u64,
    },

    /// The input violates a rule of its format.
    #[error("{0}")]
    Invalid(String),

    /// An edit that the NPC numbers refuse, and what the window asks about then: `npc_gap` with `row:key`, the NPC and the
    /// number it was given (and `:last` when no later NPC of its type is behind it; empty when there is nothing to ask), or
    /// `npc_numbers` and `npc_twins` with the type to repair first.
    #[error("{why}")]
    Npc {
        code: &'static str,
        why: String,
        token: String,
    },

    /// The input is sound, but the format chosen for it cannot hold it.
    #[error("{0}")]
    Misfit(String),

    /// A feature the input uses that this build does not support.
    #[error("unsupported: {0}")]
    Unsupported(String),

    /// A digest did not match the value the container recorded.
    #[error("integrity check failed: {0}")]
    Integrity(String),

    /// A key file is missing, malformed, or not the one the input needs.
    #[error("key: {0}")]
    Key(String),

    /// A filesystem operation failed. Another program's hold is said in words a user can act on ([`io_words`]).
    #[error("{}", io_words(&shown(path), source))]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl FormatError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T> = std::result::Result<T, FormatError>;

/// Windows: the file is open in another program (`ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`).
pub const IN_USE: [i32; 2] = [32, 33];
/// Windows: access is denied (`ERROR_ACCESS_DENIED`): a read-only file, one this account may not write, or a rename
/// over a file another program holds.
pub const DENIED: i32 = 5;
/// The programs that hold a client's or a server's files open while they run.
pub const HOLDERS: &str = "the game (game.exe) or the server (ps_game.exe, ps_dbAgent.exe)";

/// A step tried again until it was given up: the last try's error, and how many tries were made. The system's own error
/// stays inside, so [`in_use`] and [`denied`] still know it.
#[derive(Debug, thiserror::Error)]
#[error(
    "{last} ({tries} tries were made: another program holds the file, or it may not be written here)"
)]
pub struct TriedAgain {
    #[source]
    pub last: std::io::Error,
    pub tries: u32,
}

/// The system's code for `e`, also when `e` is a [`TriedAgain`] around it.
fn os_code(e: &std::io::Error) -> Option<i32> {
    e.raw_os_error().or_else(|| {
        let tried = e.get_ref()?.downcast_ref::<TriedAgain>()?;
        tried.last.raw_os_error()
    })
}

/// Whether Windows refused `e` because another program holds the file. Off Windows the same numbers mean other
/// errors (32 is a broken pipe there), so it is never true.
pub fn in_use(e: &std::io::Error) -> bool {
    cfg!(windows) && os_code(e).is_some_and(|code| IN_USE.contains(&code))
}

/// Whether Windows denied access for `e` ([`DENIED`]); never true off Windows.
pub fn denied(e: &std::io::Error) -> bool {
    cfg!(windows) && os_code(e) == Some(DENIED)
}

/// `path` as the user knows it: without Windows' `\\?\` (and `\\?\UNC\` as `\\`).
pub fn shown(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        },
        None => text.into_owned(),
    }
}

/// What happened to `shown` (a file as the user knows it), in words: another program's hold says what to do next, any
/// other error keeps the system's own words.
pub fn io_words(shown: &str, e: &std::io::Error) -> String {
    if in_use(e) {
        format!(
            "{shown} is open in another program, such as {HOLDERS}: close it there, then try again"
        )
    } else {
        format!("{shown}: {e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_file_says_who_may_hold_it_and_what_to_do() {
        for code in IN_USE {
            let e = FormatError::io(
                r"C:\Game\Data\Item.SData",
                std::io::Error::from_raw_os_error(code),
            );
            let words = e.to_string();
            if cfg!(windows) {
                assert!(
                    words.starts_with(r"C:\Game\Data\Item.SData is open in another program"),
                    "{words}"
                );
                assert!(
                    words.contains("game.exe") && words.contains("ps_game.exe"),
                    "{words}"
                );
                assert!(words.ends_with("close it there, then try again"), "{words}");
            } else {
                assert!(!words.contains("another program"), "{words}");
            }
        }
    }

    #[test]
    fn a_path_is_shown_without_the_long_path_prefix() {
        let e = FormatError::io(r"\\?\C:\Game\a.txt", std::io::Error::other("gone"));
        assert_eq!(e.to_string(), r"C:\Game\a.txt: gone");
        assert_eq!(
            shown(std::path::Path::new(r"\\?\UNC\pc\share\a")),
            r"\\pc\share\a"
        );
    }

    #[test]
    fn any_other_error_keeps_the_systems_words() {
        let e = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        assert_eq!(io_words("Item.SData", &e), "Item.SData: no such file");
        assert!(!in_use(&std::io::Error::from_raw_os_error(2)));
        assert_eq!(
            denied(&std::io::Error::from_raw_os_error(DENIED)),
            cfg!(windows)
        );
    }
}
