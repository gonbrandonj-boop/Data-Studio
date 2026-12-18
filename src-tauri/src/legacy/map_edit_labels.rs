//! The label files a named box taken out re-points (`world_write::box_labels`): they name a box by its row, so each
//! line after the box moves up one and the box's own lines go. They are staged with the `.wld` as one change; a Save
//! As writes them beside the copy ([`beside`]).

use std::path::{Path, PathBuf};

use studio_formats::crypto::sha256;
use studio_formats::legacy::world_write::{self as ww, Form, box_labels};

use super::{Op, bad};
use crate::error::CommandResult;
use crate::legacy::changes::refuse;
use crate::legacy::route::bytes_now;
use crate::legacy::tables::Part;
use crate::state::AppState;

/// The label files of the map `entry` (named `title`) of client `id` re-pointed for `ops` over its bytes `before`: a
/// part for each one that changes, with its name. Empty when no named box of `before` is taken out. Refused, with its
/// file's name, when a label file cannot be read as one.
pub(super) fn label_parts(
    state: &AppState,
    id: u64,
    (form, title): (Form, &str),
    before: &[u8],
    ops: &[Op],
) -> CommandResult<Vec<(String, Part)>> {
    let Form::World { .. } = form else {
        return Ok(Vec::new());
    };
    let steps: Vec<(bool, usize)> = (ops.iter())
        .filter_map(|op| match op {
            Op::AddBox { list, .. } if list == "areas" => Some((true, 0)),
            Op::RemoveRow { list, row, .. } if list == "areas" => Some((false, *row)),
            _ => None,
        })
        .collect();
    if !steps.iter().any(|(added, _)| !added) {
        return Ok(Vec::new());
    }
    let count = ww::map(form, before)
        .and_then(|m| m.list("areas").map(|l| l.rows.len()))
        .map_err(bad)?;
    let moved = box_labels::moved_rows(count, steps);
    if moved.iter().enumerate().all(|(k, m)| *m == Some(k)) {
        return Ok(Vec::new());
    }
    // Only boxes at the end taken out: no line names another box now, so a file that does not read is left as it is.
    let shifted = moved
        .iter()
        .enumerate()
        .any(|(k, m)| m.is_some_and(|j| j != k));
    let names: Vec<(usize, String)> = {
        let archive = state.archive(id)?;
        (0..archive.pack.entries().len())
            .map(|k| (k, archive.pack.display_name(k)))
            .filter(|(_, n)| box_labels::is_label_of(title, n))
            .collect()
    };
    let mut parts = Vec::new();
    for (entry, name) in names {
        let bytes = bytes_now(state, id, entry)?;
        let new = match box_labels::relabel(&bytes, &moved) {
            Ok(new) => new,
            Err(_) if !shifted => None,
            Err(e) => {
                return Err(refuse(format!(
                    "{name} names the named boxes by their row, and it cannot be re-pointed: {e}. Nothing was saved."
                )));
            }
        };
        if let Some(new) = new {
            let was = sha256(&bytes);
            parts.push((
                name,
                Part {
                    entry,
                    was,
                    bytes: new,
                },
            ));
        }
    }
    Ok(parts)
}

/// Where the re-pointed label files `labels` of the map `title` go beside its copy `target`: `<copy>.txt` for
/// `<map>.txt`, `<copy>_XX.txt` for `<map>_XX.txt`. Refused, with nothing written, when a file there is not a label
/// file: it would be lost.
pub(super) fn beside(
    target: &Path,
    title: &str,
    labels: Vec<(String, Part)>,
) -> CommandResult<Vec<(PathBuf, Vec<u8>)>> {
    let file = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).to_owned();
    let map_len = file(title).len().saturating_sub(".wld".len());
    let copy = (target.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = Vec::new();
    for (name, part) in labels {
        let label = file(&name);
        let Some(rest) = label.get(map_len..) else {
            return Err(refuse(format!("{name} is not a label file of {title}")));
        };
        let path = target.with_file_name(format!("{copy}{rest}"));
        let there = match std::fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(refuse(format!(
                    "{} cannot be read ({e}): nothing was written.",
                    path.display()
                )));
            }
        };
        if there.is_some_and(|b| box_labels::relabel(&b, &[]).is_err()) {
            return Err(refuse(format!(
                "{} is there and is not a label file: the map's re-pointed labels would replace it. Nothing was \
                 written; save the map under another name.",
                path.display()
            )));
        }
        out.push((path, part.bytes));
    }
    Ok(out)
}
