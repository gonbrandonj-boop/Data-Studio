//! Server maps (`.svmap`) as files of the table editor ([`crate::commands::table_files`]).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use studio_formats::tables::Session;
use studio_formats::tables::labels::{Label, LabelSource, Target, is_placeholder};
use studio_formats::tables::server_map;

use crate::commands::table_files::{DiskFile, FileFormat, TableFile};
use crate::commands::tables::code_page;
use crate::error::{CommandError, CommandResult};
use crate::file_io::{name_of, utc_today};
use crate::legacy::map_names::OwnNames;
use crate::state::AppState;

pub mod check;
pub mod hidden;
pub mod values;
pub mod view;
pub mod walls;

pub fn is_map(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svmap"))
}

/// The number of the map a file is: the one its name starts with.
pub(crate) fn number_of(path: &Path) -> Option<u32> {
    let name = name_of(path);
    let end = name.find(|c: char| !c.is_ascii_digit())?;
    // "2nd.svmap" is not map 2.
    let word = name[end..].starts_with(char::is_alphanumeric);
    name[..end].parse().ok().filter(|_| !word)
}

/// A map file as a table. It needs no project and no layouts.
pub fn read(state: &AppState, data: DiskFile) -> CommandResult<(Session, TableFile)> {
    let doc = server_map::open(&data.original)
        .map_err(|e| CommandError::new("invalid_data", format!("{}: {e}", name_of(&data.path))))?;
    // A linked server's map is named by its own files only.
    let names = crate::legacy::server::data_of(state, &data.path);
    let file = TableFile {
        data,
        texts: None,
        format: FileFormat::ServerMap,
        // The table's layout is made with it.
        layouts: Arc::default(),
        project: state.project().ok().map(Arc::new),
        names: names.map(|data| Arc::new(OwnNames::server(data))),
    };
    Ok((Session::of(doc, code_page(state)), file))
}

/// The file of an open map with the table's values; `opened` is the file it was opened from. It has had the save's
/// last look ([`candidate`]).
pub fn bytes_of(session: &Session, opened: &[u8]) -> CommandResult<Vec<u8>> {
    candidate(session, opened, &written)
}

/// The file as the table writes it.
pub(crate) fn written(session: &Session, opened: &[u8]) -> CommandResult<Vec<u8>> {
    session.require_valid()?;
    Ok(server_map::write(&session.doc, opened)?)
}

/// What makes the file to save of an open map from its table: the table's own writer in the program. A test hands in
/// one that damages the file, to see the save refuse it.
pub(crate) type Maker<'a> = &'a dyn Fn(&Session, &[u8]) -> CommandResult<Vec<u8>>;

/// The file to save of an open map: what `make` gives, let through only when it is that map whole and nothing else
/// ([`server_map::verify`]). One cut short, one with bytes added and one with a byte changed are refused here, before
/// anything is written anywhere.
pub(crate) fn candidate(
    session: &Session,
    opened: &[u8],
    make: Maker<'_>,
) -> CommandResult<Vec<u8>> {
    let bytes = make(session, opened)?;
    server_map::verify(&session.doc, opened, &bytes)?;
    Ok(bytes)
}

/// `2026-12-08 14-03-22 UTC`: the studio cannot read the local time zone.
pub(crate) fn time_text(now: SystemTime) -> String {
    let (y, m, d) = utc_today(now);
    let seconds = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() % 86_400);
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    format!(
        "{y:04}-{m:02}-{d:02} {hours:02}-{minutes:02}-{:02} UTC",
        seconds % 60
    )
}

/// The rows of `target` in `keys` whose name in `names` holds `query`, which is lower case: that name, then the ones it starts,
/// then the rest. No map can have monster 0.
pub(crate) fn find_named(
    names: &dyn LabelSource,
    target: Target,
    keys: impl Iterator<Item = u64>,
    query: &str,
    most: usize,
) -> Vec<(u64, String)> {
    let keys: BTreeSet<u64> = (keys.filter(|&key| key != 0 || target != Target::Monster)).collect();
    let mut found: Vec<(u8, u64, String)> = Vec::new();
    for key in keys {
        let Some(Label { name, .. }) = names.label(target, key) else {
            continue;
        };
        let lower = name.to_lowercase();
        if is_placeholder(&name) || !lower.contains(query) {
            continue;
        }
        let rank = match lower.strip_prefix(query) {
            Some("") => 0,
            Some(rest) if rest.starts_with(", level ") => 0,
            Some(_) => 1,
            None => 2,
        };
        found.push((rank, key, name));
    }
    found.sort();
    found.truncate(most);
    found
        .into_iter()
        .map(|(_, key, name)| (key, name))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod check_tests;
#[cfg(test)]
pub(crate) mod hidden_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests;
#[cfg(test)]
mod view_tests;
