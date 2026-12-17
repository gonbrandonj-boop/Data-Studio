//! The write of an extraction job ([`super::archive::start_extract`]), holding its folder's lock.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::FormatError;
use studio_formats::archive::ClientArchive;
use studio_formats::archive::extract::{ExtractOptions, ExtractReport, extract_entries_with};
use studio_formats::archive::folder_write::FolderLock;

/// What the words of a refused extraction folder start with.
const WHAT: &str = "The extraction folder";

/// The words for an extraction folder in key material: they name no path.
const INTO_KEY_MATERIAL: &str = "The extraction folder is, or lies in, a folder holding key material: the studio never \
                                 writes there. Nothing was extracted.";

/// Refuses an extraction folder that is, or lies in, key material, as chosen or as Windows finally opens it
/// ([`crate::legacy::build::is_key_material`]), before anything is made or taken; the words name no path.
pub(crate) fn refuse_key_material(dest: &Path) -> studio_formats::Result<()> {
    if crate::legacy::build::is_key_material(dest) {
        return Err(FormatError::Invalid(INTO_KEY_MATERIAL.to_owned()));
    }
    Ok(())
}

/// [`extract_entries_with`] holding `dest`'s lock, made first if need be: no build writes the folder while an
/// extraction does, and an extraction refuses a folder a build (or a studio saving it) writes. The
/// lock is waited for as a save waits; refused, the words name what holds it, and the folders this extraction made for
/// `dest` ([`make_dest`]) are removed again, each only if empty. Key material is refused first ([`refuse_key_material`]),
/// and each entry whose folder a link leads into key material fails. The folder is held from then on and written
/// only as Windows resolved it then: a link in `dest` pointed elsewhere sends nothing there.
/// The lock is let go when it returns, before the job's end is told, so a whole-client queue's next object takes it at
/// once. With the report come the words for a hold other studios may not have seen, logged here.
pub(crate) fn extract_locked(
    pack: &ClientArchive,
    indices: &[usize],
    dest: &Path,
    options: &ExtractOptions,
    cancel: &AtomicBool,
    progress: impl FnMut(usize, usize),
) -> studio_formats::Result<(ExtractReport, String)> {
    refuse_key_material(dest)?;
    #[cfg(test)]
    crate::legacy::build_pin::step("key checked");
    let made = make_dest(dest, |dir| !dir.exists()).map_err(|source| FormatError::Io {
        path: dest.to_path_buf(),
        source,
    })?;
    let pinned = crate::legacy::build_pin::pinned(dest.to_path_buf(), WHAT, || {
        crate::error::CommandError::new("invalid_input", INTO_KEY_MATERIAL)
    });
    let pin = match pinned {
        Ok(pin) => pin,
        Err(e) => {
            unmake(&made);
            return Err(FormatError::Invalid(e.message));
        }
    };
    let lock = FolderLock::take_waiting(&pin.real, "an extraction").and_then(|taken| {
        taken.map_err(|by| {
            FormatError::Invalid(format!(
                "{} is being written by {by}: nothing was extracted. Wait until that ends, or choose another folder.",
                dest.display()
            ))
        })
    });
    let lock = match lock {
        Ok(lock) => lock,
        Err(e) => {
            drop(pin);
            unmake(&made);
            return Err(e);
        }
    };
    let unnoted = lock.unnoted().map_or_else(String::new, |why| {
        tracing::warn!("extract: {why}");
        format!("; {why}")
    });
    // Each entry's folder, as Windows resolves it, is checked by the studio's rule for key material too.
    let options = ExtractOptions {
        key_material: Some(|folder| crate::guard::key_material(folder).is_some()),
        ..options.clone()
    };
    pin.still(WHAT)
        .map_err(|e| FormatError::Invalid(format!("{}{unnoted}", e.message)))?;
    match extract_entries_with(pack, indices, &pin.real, &options, cancel, progress) {
        Ok(report) => Ok((report, unnoted)),
        Err(e) if unnoted.is_empty() => Err(e),
        Err(e) => Err(FormatError::Invalid(format!("{e}{unnoted}"))),
    }
}

/// Makes `dest`, and each folder above it that `missing` says is not there, one at a time, outermost first.
/// Only those this call made count as its own: one another program made meanwhile is there already
/// (`AlreadyExists`) and is not. The folders made, outermost first; a failure removes them again.
pub(crate) fn make_dest(
    dest: &Path,
    missing: impl Fn(&Path) -> bool,
) -> std::io::Result<Vec<PathBuf>> {
    let mut wanted: Vec<&Path> = dest.ancestors().take_while(|dir| missing(dir)).collect();
    wanted.reverse();
    let mut made = Vec::new();
    for dir in wanted {
        match std::fs::create_dir(dir) {
            Ok(()) => made.push(dir.to_path_buf()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                unmake(&made);
                return Err(e);
            }
        }
    }
    Ok(made)
}

/// Removes the folders `made` ([`make_dest`]), innermost first, each only if empty; a folder something was put in
/// meanwhile stays, and so does every folder above it.
pub(crate) fn unmake(made: &[PathBuf]) {
    for dir in made.iter().rev() {
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
    }
}
