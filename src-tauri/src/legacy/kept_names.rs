//! What the name of a kept file says of how it came to be left, and what happens to one after its steps were
//! brought back.
//!
//! A document's kept steps (`mesh_doc_keep.rs`, `step_keep.rs`) are in a file named after the client, the file, the
//! moment and the process: `<key>-<ms>-<pid>-<n><suffix>`. Three things can leave such a file behind, and the next
//! studio must not take one for another:
//!
//! - a studio that **stopped** (it crashed, or was ended): the name is as it was written;
//! - a studio that was **closed** with steps its change list did not have: its file is renamed to end in
//!   `.kept<suffix>` as it closes;
//! - a file whose steps were brought back **only in part** (a record of it was not whole, or a step was refused):
//!   it is renamed to end in `.aside<suffix>` and stays as it is, byte for byte, until somebody discards it.
//!
//! A rename changes no byte of a file. One that cannot be made leaves the file under the name it had, which is said.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::table_journal::remove_held;

/// How a kept file came to be left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftHow {
    /// By a studio that stopped without closing.
    Stopped,
    /// By a studio that was closed with these steps not in the change list.
    Closed,
    /// Set aside after a bring-back that could not take all of it.
    Aside,
}

const CLOSED: &str = ".kept";
const ASIDE: &str = ".aside";

/// What the name `name`, which ends in `suffix`, says.
pub(crate) fn how(name: &str, suffix: &str) -> LeftHow {
    let stem = name.strip_suffix(suffix).unwrap_or(name);
    if stem.ends_with(ASIDE) {
        LeftHow::Aside
    } else if stem.ends_with(CLOSED) {
        LeftHow::Closed
    } else {
        LeftHow::Stopped
    }
}

/// `path` with its name saying `how`.
fn named(path: &Path, suffix: &str, how: LeftHow) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(suffix)?;
    let stem = (stem.strip_suffix(CLOSED))
        .or_else(|| stem.strip_suffix(ASIDE))
        .unwrap_or(stem);
    let mark = match how {
        LeftHow::Stopped => "",
        LeftHow::Closed => CLOSED,
        LeftHow::Aside => ASIDE,
    };
    Some(path.with_file_name(format!("{stem}{mark}{suffix}")))
}

/// Renames the kept file at `path` so that its name says `how`. Its new place.
pub(crate) fn mark(path: &Path, suffix: &str, how: LeftHow) -> std::io::Result<PathBuf> {
    let to = named(path, suffix, how)
        .ok_or_else(|| std::io::Error::other("its name is not one the studio gave"))?;
    if to != path {
        std::fs::rename(path, &to)?;
    }
    Ok(to)
}

/// What became of a left file after its steps were brought back into a document that keeps them itself.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// Every record of it was read and every step made: it is removed.
    Removed,
    /// It could not be removed, and is offered again although its steps are in the document.
    NotRemoved(String),
    /// Not all of it was brought back: it is set aside, unchanged, under this name.
    Aside(String),
    /// It could not be renamed: it stays where it was, unchanged.
    NotSetAside(String),
}

impl Settled {
    /// What the document says of it; nothing when the file simply went.
    pub(crate) fn words(&self) -> Option<String> {
        match self {
            Settled::Removed => None,
            Settled::NotRemoved(why) => Some(format!(
                "The kept file was not removed ({why}): it is offered again, although its steps are in this \
                 document now."
            )),
            Settled::Aside(name) => Some(format!(
                "The kept file was not changed: it is set aside as {name} in the studio's journal folder, with \
                 everything it holds, until you discard it."
            )),
            Settled::NotSetAside(why) => Some(format!(
                "The kept file was not changed and could not be set aside ({why}): it stays where it was, with \
                 everything it holds, until you discard it."
            )),
        }
    }
}

/// Settles the left file at `path` after a bring-back. `all`: every record of it was read and every step made.
pub(crate) fn settle(path: &Path, suffix: &str, all: bool) -> Settled {
    if all {
        return match remove_held(path) {
            Ok(()) => Settled::Removed,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settled::Removed,
            Err(e) => Settled::NotRemoved(e.to_string()),
        };
    }
    match mark(path, suffix, LeftHow::Aside) {
        Ok(to) => Settled::Aside(
            to.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
        Err(e) => Settled::NotSetAside(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    const SUFFIX: &str = ".shsteps";

    #[test]
    fn a_name_says_how_the_file_was_left_and_a_rename_changes_no_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc-1-2-3.shsteps");
        std::fs::write(&path, b"what was kept").unwrap();
        assert_eq!(how("abc-1-2-3.shsteps", SUFFIX), LeftHow::Stopped);

        let closed = mark(&path, SUFFIX, LeftHow::Closed).unwrap();
        assert_eq!(closed.file_name().unwrap(), "abc-1-2-3.kept.shsteps");
        assert_eq!(how("abc-1-2-3.kept.shsteps", SUFFIX), LeftHow::Closed);
        assert!(!path.exists());
        assert_eq!(std::fs::read(&closed).unwrap(), b"what was kept");

        // One mark takes the place of another: a file never carries two.
        let aside = mark(&closed, SUFFIX, LeftHow::Aside).unwrap();
        assert_eq!(aside.file_name().unwrap(), "abc-1-2-3.aside.shsteps");
        assert_eq!(how("abc-1-2-3.aside.shsteps", SUFFIX), LeftHow::Aside);
        assert_eq!(std::fs::read(&aside).unwrap(), b"what was kept");
        assert_eq!(mark(&aside, SUFFIX, LeftHow::Aside).unwrap(), aside);

        // A name the studio never gave is left alone.
        let other = dir.path().join("notes.txt");
        std::fs::write(&other, b"x").unwrap();
        assert!(mark(&other, SUFFIX, LeftHow::Aside).is_err());
        assert!(other.exists());
    }

    #[test]
    fn a_file_brought_back_whole_goes_and_one_brought_back_in_part_is_set_aside_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let whole = dir.path().join("abc-1-2-3.shsteps");
        std::fs::write(&whole, b"every step").unwrap();
        assert_eq!(settle(&whole, SUFFIX, true), Settled::Removed);
        assert!(!whole.exists());
        assert_eq!(Settled::Removed.words(), None);
        // Gone already (another studio discarded it): nothing is left to say.
        assert_eq!(settle(&whole, SUFFIX, true), Settled::Removed);

        let part = dir.path().join("abc-4-5-6.shsteps");
        std::fs::write(&part, b"three steps and a hole").unwrap();
        let settled = settle(&part, SUFFIX, false);
        assert_eq!(
            settled,
            Settled::Aside("abc-4-5-6.aside.shsteps".to_owned())
        );
        let words = settled.words().unwrap();
        assert!(
            words.contains("set aside as abc-4-5-6.aside.shsteps"),
            "{words}"
        );
        assert!(words.contains("until you discard it"), "{words}");
        assert_eq!(
            std::fs::read(dir.path().join("abc-4-5-6.aside.shsteps")).unwrap(),
            b"three steps and a hole"
        );

        // A file that is not there cannot be set aside, and that is said.
        let settled = settle(&part, SUFFIX, false);
        assert!(matches!(settled, Settled::NotSetAside(_)), "{settled:?}");
        assert!(settled.words().unwrap().contains("could not be set aside"));
    }
}
