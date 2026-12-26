//! The folders a build checks ([`super::build`]), held from their checks to its end, and the
//! checks that it reads and writes only in them as they were checked.

use std::path::{Path, PathBuf};

use studio_formats::FormatError;
use studio_formats::sah::build::{self, Sink};

use super::build::{io, real_of, refuse};
use crate::error::{CommandError, CommandResult};

/// The folder `real` opened so that others may read and write in it, and neither move nor remove it.
#[cfg(windows)]
fn hold(real: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    /// The rights to list a folder and read its attributes. A handle with them counts when others ask to move or remove
    /// the folder; one with none does not.
    const LIST: u32 = 1 | 0x80;
    const READ_AND_WRITE: u32 = 1 | 2;
    /// What opens a folder.
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    std::fs::OpenOptions::new()
        .access_mode(LIST)
        .share_mode(READ_AND_WRITE)
        .custom_flags(BACKUP_SEMANTICS)
        .open(real)
}

/// Linux lets nobody hold a folder in its place: a folder moved or swapped meanwhile is seen by the checks of each file
/// ([`inside`]) and of the folder ([`Pinned`]), not prevented.
#[cfg(not(windows))]
fn hold(real: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(real)
}

/// A folder a build checked, held open from its checks to the build's end, so that neither
/// it nor any folder above it can be moved or removed meanwhile: `real` names it as Windows resolved it then, and the
/// build reads and writes only through `real`.
pub(crate) struct Pinned {
    /// The folder as the user chose it, made absolute: the words name it.
    pub chosen: PathBuf,
    pub real: PathBuf,
    _held: std::fs::File,
}

impl Pinned {
    /// Refused, as `what`, unless the folder chosen still leads to the folder held: a link in it was pointed elsewhere
    /// since it was checked.
    pub(crate) fn still(&self, what: &str) -> CommandResult<()> {
        match std::fs::canonicalize(&self.chosen) {
            Ok(now) if now == self.real => Ok(()),
            _ => Err(elsewhere(what, &self.chosen)),
        }
    }
}

/// The words for a folder that leads to another folder now than when it was checked; they name only the folder chosen.
pub(super) fn elsewhere(what: &str, chosen: &Path) -> CommandError {
    refuse(format!(
        "{what} {} leads to another folder now than when it was checked (a link in it was changed), so nothing was read \
         or written. Choose it again.",
        chosen.display()
    ))
}

/// What a test does at a step it is told of.
#[cfg(test)]
pub(crate) type AtStep = Box<dyn FnMut(&str)>;

#[cfg(test)]
std::thread_local! {
    /// What a test does at a step of a pin or an extraction's checks (there it points a link elsewhere).
    pub(crate) static AT_STEP: std::cell::RefCell<Option<AtStep>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs the test's [`AT_STEP`] for `step`.
#[cfg(test)]
pub(crate) fn step(step: &str) {
    AT_STEP.with_borrow_mut(|at| {
        if let Some(run) = at {
            run(step);
        }
    });
}

/// `chosen` held ([`Pinned`]), as `what`; refused as `key` when Windows finally opens it in key material.
pub(crate) fn pinned(
    chosen: PathBuf,
    what: &str,
    key: fn() -> CommandError,
) -> CommandResult<Pinned> {
    #[cfg(test)]
    step("resolving");
    let real = real_of(&chosen)?;
    if crate::guard::key_material(&real).is_some() {
        return Err(key());
    }
    #[cfg(test)]
    step("resolved");
    let held = hold(&real).map_err(|e| io(&chosen, e))?;
    #[cfg(test)]
    step("opened");
    // Held, it and every folder above it stay where they are, so `real` names it from now on, unless a link was put
    // into `real` just before it was opened: that shows in its final path now, or (taken out again since) in the
    // folder held not being the one `real` names.
    let folder = held.metadata().map_err(|e| io(&chosen, e))?.is_dir();
    if !folder
        || std::fs::canonicalize(&real).ok().as_ref() != Some(&real)
        || !is_at(&held, &real).map_err(|e| io(&chosen, e))?
    {
        return Err(elsewhere(what, &chosen));
    }
    Ok(Pinned {
        chosen,
        real,
        _held: held,
    })
}

/// Whether `file`, as opened, is the file or folder `path` names now (their file ids; `path` is opened for its id alone).
pub(crate) fn is_at(file: &std::fs::File, path: &Path) -> std::io::Result<bool> {
    Ok(same_file::Handle::from_path(path)? == same_file::Handle::from_file(file.try_clone()?)?)
}

/// Whether `file`, opened by `path`, lies in the folder `real` as it was checked: what `path` leads to now is
/// that very file, and its final path lies in `real`.
pub(super) fn inside(real: &Path, path: &Path, file: &std::fs::File) -> std::io::Result<bool> {
    let now = std::fs::canonicalize(path)?;
    Ok(now.starts_with(real) && is_at(file, &now)?)
}

/// `e` with the folder held named as it was chosen.
pub(super) fn as_chosen(e: CommandError, pin: &Pinned) -> CommandError {
    let (real, chosen) = (
        pin.real.display().to_string(),
        pin.chosen.display().to_string(),
    );
    CommandError {
        message: e.message.replace(&real, &chosen),
        ..e
    }
}

/// Gives `sink` the bytes of `file`, below the folder `from`, once it is shown, as opened, to lie in that folder as
/// it was checked ([`inside`]); through a link put there since, it is refused, and no byte of it is read. So is a file with
/// other names on disk.
pub(super) fn read_inside(
    from: &Pinned,
    file: &Path,
    sink: &mut Sink<'_>,
) -> Result<(), FormatError> {
    let path = from.real.join(file);
    let io = |source| FormatError::Io {
        path: from.chosen.join(file),
        source,
    };
    let outside = || {
        FormatError::Invalid(format!(
            "{} leads outside the folder built from now, or into key material (a link was put there since the folder \
             was checked), so none of it was read and nothing was kept",
            file.display()
        ))
    };
    // Where a link swapped in leads is refused before the file is opened at all.
    let now = std::fs::canonicalize(&path).map_err(io)?;
    if !now.starts_with(&from.real) || crate::guard::key_material(&now).is_some() {
        return Err(outside());
    }
    let Some(opened) = crate::hard_links::open_own(&path).map_err(io)? else {
        return Err(FormatError::Invalid(format!(
            "{}: {}. None of it was read and nothing was kept",
            file.display(),
            crate::hard_links::OTHER_NAMES
        )));
    };
    if !inside(&from.real, &path, &opened).map_err(io)? {
        return Err(outside());
    }
    build::pieces_of_file(opened, &from.chosen.join(file), sink)
}
