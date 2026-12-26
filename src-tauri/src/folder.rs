//! A client's folder of extracted files: the check before one opens, its listing, and what a write that was cut off left
//! in it ([`list_repaired`]).

pub mod kept;

use std::collections::HashSet;
use std::path::Path;
use std::time::SystemTime;

use studio_formats::archive::folder::{FolderListing, list_folder};
use studio_formats::archive::folder_repair::{CutOff, repair};
use studio_formats::archive::folder_write::FolderLock;

use crate::commands::archive::canonical;
use crate::error::{CommandError, CommandResult};
use crate::project::{depth_below, is_drive};

fn refuse(why: String) -> CommandError {
    CommandError::new("invalid_input", why)
}

fn not_found(root: &Path) -> CommandError {
    CommandError::new(
        "io",
        format!(
            "The folder {} cannot be found: it was renamed or moved, or its drive is not connected.",
            root.display()
        ),
    )
}

/// Refuses `root` when it is no folder of extracted files, or when the place kept in `project` would lie in it.
pub(crate) fn check(root: &Path, project: &Path) -> CommandResult<()> {
    let shown = root.display();
    if !root.is_dir() {
        return Err(not_found(root));
    }
    let real = canonical(root);
    if is_drive(&real) {
        return Err(refuse(format!(
            "{shown} is a whole drive. Choose the folder the files were extracted to."
        )));
    }
    if depth_below(project, root).is_some() {
        return Err(refuse(format!(
            "The folder {} the studio keeps its changes in is in the folder of extracted files. Move the extracted files out of it.",
            project.display()
        )));
    }
    Ok(())
}

/// The files of `root`; a message in words when it cannot be read.
fn list(root: &Path) -> CommandResult<FolderListing> {
    list_folder(root).map_err(|e| match root.is_dir() {
        true => CommandError::new("io", format!("The folder cannot be read: {e}")),
        false => not_found(root),
    })
}

/// [`list`], after what a studio left that was ended while it wrote is put right. `cut_off` is what was found before.
/// While another studio writes into the folder its temporary files are left alone. The old versions the writes `finished`
/// left are kept already, so those only have to go. `first` checks the first listing before anything is put right: a
/// refusal there changes nothing (one walk for the open's check and its list).
pub(crate) fn list_repaired(
    root: &Path,
    project: &Path,
    mut cut_off: Vec<CutOff>,
    finished: &HashSet<String>,
    first: impl FnOnce(&FolderListing) -> CommandResult<()>,
) -> CommandResult<(FolderListing, Vec<CutOff>)> {
    let list = || -> CommandResult<FolderListing> {
        let mut listing = list(root)?;
        listing.temporary.retain(|name| {
            let over = finished.iter().any(|tag| name.contains(tag.as_str()));
            if over {
                let _ = std::fs::remove_file(studio_formats::disk::below(root, name));
            }
            !over
        });
        Ok(listing)
    };
    let listing = list()?;
    first(&listing)?;
    cut_off.retain(|c| c.back);
    if listing.temporary.is_empty() {
        return Ok((listing, cut_off));
    }
    let time = crate::server_maps::time_text(SystemTime::now());
    let found = match repairing(root) {
        Ok(Some(_lock)) => repair(root, project, &listing.temporary, &time),
        Ok(None) => return Ok((listing, cut_off)),
        Err(e) => Err(e),
    };
    match found {
        Ok(found) => {
            for c in &found {
                tracing::warn!("folder: a write was cut off: {c:?}");
            }
            let again = |c: &CutOff| {
                found
                    .iter()
                    .any(|f| (&f.name, f.at_ms) == (&c.name, c.at_ms))
            };
            cut_off.retain(|c| !again(c));
            cut_off.extend(found);
        }
        Err(e) => tracing::warn!("folder: what a cut-off write left is still there: {e}"),
    }
    Ok((list()?, cut_off))
}

/// The folder's lock for a refresh's repair of what a cut-off write left, held as a refresh; `None` while another
/// job holds it.
fn repairing(root: &Path) -> studio_formats::Result<Option<FolderLock>> {
    let lock = FolderLock::take_for(root, "a refresh of a folder project")?.ok();
    if let Some(why) = lock.as_ref().and_then(FolderLock::unnoted) {
        tracing::warn!("folder: {why}");
    }
    Ok(lock)
}
