//! An edit of the old-client map page applies only where its row (or name) still holds the bytes
//! it was made against. Each edit keeps their SHA-256 from its first reading ([`Op::held_mut`]); on a file that changed
//! under the edits ("Apply them to the file as it is now"), one whose row holds other bytes now (a row added or taken
//! out before it, or its values changed) is refused in words, never written to another row.

use studio_formats::crypto::sha256;
use studio_formats::legacy::world_write::{self as ww, Cell, Form};
use studio_formats::tables::text::{CodePage, show_codepage};

use super::changes::refuse;
use super::map_edit::{Op, bad};
use crate::error::{CommandError, CommandResult};

/// The code of an edit refused because its row or name no longer holds what it held when it was made.
pub(super) const MOVED: &str = "moved";

/// What `op` writes where, in words the user can type it again from: `Row 1 of Buildings: X "7.25"`. `place` names its
/// row or name; `label` a column by its key.
fn words(op: &Op, place: &str, label: &dyn Fn(&str) -> String) -> String {
    match op {
        Op::Set {
            column,
            value,
            also,
            was,
            ..
        } => {
            let values: Vec<String> = std::iter::once((column, value))
                .chain(also.iter().map(|a| (&a.column, &a.value)))
                .enumerate()
                .map(|(k, (c, v))| format!("{} \"{v}\"{}", label(c), before(was.get(k))))
                .collect();
            format!("{place}: {}", values.join(", "))
        }
        Op::Rename { name, was, .. } => {
            format!("{place}: renamed \"{name}\"{}", before(was.as_ref()))
        }
        Op::Add { name, .. } => format!("{place}: \"{name}\" added where it is"),
        Op::RemoveRow {
            with_server: Some(_),
            ..
        } => format!("{place}: taken out with its row of the server's map"),
        Op::Delete { .. } | Op::RemoveRow { .. } => format!("{place}: taken out"),
        Op::AppendRow { .. } => format!("{place}: a new row like it added after the last"),
        Op::AddBox { names, .. } => format!(
            "{place}: a new box of {} added after the last",
            names.join(", ")
        ),
        Op::Replace { from, name, .. } => format!("{place}: \"{from}\" replaced by \"{name}\""),
        Op::Heights { .. }
        | Op::Ground(_)
        | Op::Paint(_)
        | Op::Line(_)
        | Op::Scatter(_)
        | Op::Cover(_)
        | Op::Layer(_)
        | Op::Water(_) => place.to_owned(),
    }
}

/// ` (was "5")` after a value whose edit keeps what it took the place of.
fn before(was: Option<&String>) -> String {
    was.map_or_else(String::new, |w| format!(" (was \"{w}\")"))
}

/// What a row or name holds: the SHA-256 an edit keeps of it from now on, and the one edits kept before the row's
/// whole bytes were counted, which still tie such an edit to its row.
struct Holds {
    now: String,
    older: Option<String>,
}

impl Holds {
    fn is(&self, was: &str) -> bool {
        was.eq_ignore_ascii_case(&self.now)
            || (self.older.as_deref()).is_some_and(|o| was.eq_ignore_ascii_case(o))
    }
}

/// The SHA-256 of a row's whole bytes, `start` to `end`: its values, and every byte it holds that no column names.
fn whole_sha(bytes: &[u8], start: usize, end: usize) -> Option<String> {
    bytes.get(start..end).map(|row| hex::encode(sha256(row)))
}

/// The SHA-256 of a row's values at `start`, each value's own bytes counted: a number as stored, a text to its end.
/// What an edit kept before [`whole_sha`]; bytes of the row that no column names are not in it.
fn row_sha(bytes: &[u8], start: usize, columns: &[ww::Column]) -> String {
    let mut all = Vec::new();
    for c in columns {
        let width = match c.kind {
            ww::Kind::U8 => 1,
            ww::Kind::U16 => 2,
            ww::Kind::U32 | ww::Kind::I32 | ww::Kind::F32 => 4,
            ww::Kind::Text | ww::Kind::Tail => 0,
        };
        let value = match ww::cell(bytes, start, c) {
            Cell::Text(t) => t,
            Cell::Number(_) => bytes[start + c.at..start + c.at + width].to_vec(),
        };
        all.extend(value.len().to_le_bytes());
        all.extend(value);
    }
    hex::encode(sha256(&all))
}

/// `op` in [`words`], and the SHA-256 of what its row or name holds in `bytes` now, refused in words when
/// the file has no such row or name; `None` for an edit of no row or name (heights, a file added at 0).
fn held(form: Form, bytes: &[u8], op: &Op) -> Option<(String, CommandResult<Holds>)> {
    let (list, at, row) = match op {
        Op::Set { list, row, .. }
        | Op::RemoveRow { list, row, .. }
        | Op::AppendRow {
            list,
            like: Some(row),
            ..
        }
        | Op::Add {
            list,
            like: Some(row),
            ..
        } => (list, *row, true),
        Op::Rename {
            names: list, at, ..
        }
        | Op::Delete { list, at, .. } => (list, *at, false),
        Op::Add { like: None, .. }
        | Op::AppendRow { like: None, .. }
        | Op::AddBox { .. }
        | Op::Replace { .. }
        | Op::Heights { .. }
        | Op::Ground(_)
        | Op::Paint(_)
        | Op::Line(_)
        | Op::Scatter(_)
        | Op::Cover(_)
        | Op::Layer(_)
        | Op::Water(_) => {
            return None;
        }
    };
    let noun = match op {
        Op::Delete { .. } => "File",
        Op::Rename { .. } => "Name",
        _ => "Row",
    };
    let by_key = |place: &str| words(op, &format!("{noun} {at} of {place}"), &|c| c.to_owned());
    let map = match ww::map(form, bytes) {
        Ok(map) => map,
        Err(e) => return Some((by_key(list), Err(bad(e)))),
    };
    if row {
        let Ok(l) = map.list(list) else {
            return Some((
                by_key(list),
                Err(refuse(format!("the file has no list {list} now"))),
            ));
        };
        let label = |key: &str| {
            (l.columns.iter().find(|c| c.key == key))
                .map_or_else(|| key.to_owned(), |c| c.label.to_owned())
        };
        let said = words(op, &format!("{noun} {at} of {}", l.label), &label);
        let sha = (l.rows.get(at).zip(l.ends.get(at)))
            .and_then(|(&start, &end)| {
                Some(Holds {
                    now: whole_sha(bytes, start, end)?,
                    older: Some(row_sha(bytes, start, l.columns)),
                })
            })
            .ok_or_else(|| refuse(format!("{} has no row {at} now", l.label)));
        Some((said, sha))
    } else {
        let Ok(l) = map.name_list(list) else {
            return Some((
                by_key(list),
                Err(refuse(format!("the file has no names {list} now"))),
            ));
        };
        let said = words(op, &format!("{noun} {at} of {}", l.label), &|c| {
            c.to_owned()
        });
        let sha = (l.slots.get(at))
            .map(|&slot| Holds {
                now: hex::encode(sha256(ww::slot_text(bytes, slot))),
                older: None,
            })
            .ok_or_else(|| refuse(format!("{} has no name {at} now", l.label)));
        Some((said, sha))
    }
}

/// Refuses `op` (code [`MOVED`]), in words that give its row or name and its values, where its row or name no
/// longer holds what it held at its first reading ([`held`]). That first reading fills it, as a heights file's SHA-256
/// is filled, but only on the reading the edit was made on (`based`, a call with the tab's base): an edit that comes
/// with no base before its row was read is refused, not tied to whatever row the file as it is now has there.
///
/// The same first reading fills what a value set or a rename took the place of ([`originals`]).
pub(super) fn still_held(
    form: Form,
    page: CodePage,
    bytes: &[u8],
    op: &mut Op,
    based: bool,
) -> CommandResult<()> {
    let Some(was) = op.held_mut().map(|h| h.clone()) else {
        return Ok(());
    };
    let Some((said, now)) = held(form, bytes, op) else {
        return Ok(());
    };
    let noun = if matches!(op, Op::Rename { .. } | Op::Delete { .. }) {
        "name"
    } else {
        "row"
    };
    let refused = |why: String| {
        Err(CommandError::new(
            MOVED,
            format!("{said}. Not applied: {why}"),
        ))
    };
    match (was, now) {
        (None, Ok(holds)) if based => {
            originals(form, page, bytes, op);
            if let Some(h) = op.held_mut() {
                *h = Some(holds.now);
            }
            Ok(())
        }
        (None, Ok(_)) => refused(format!(
            "the studio was not told which reading of the file it was made on, so it cannot tell that this {noun} is \
             still the one it was made on."
        )),
        // The first reading of an edit the file refuses: its own words, as before.
        (None, Err(_)) => Ok(()),
        (Some(was), Ok(holds)) if holds.is(&was) => Ok(()),
        (Some(_), Ok(_)) => refused(format!(
            "that {noun} no longer holds what it held when the edit was made (a row or name was added or taken out \
             before it, or its values changed)."
        )),
        (Some(_), Err(e)) => refused(format!("{}.", e.message)),
    }
}

/// Fills what `op` takes the place of, from the file as it is before it: each value a set changes, as the tab shows
/// a value, and the name a rename changes. An edit of another kind, or of a row or name the file lacks, keeps none.
fn originals(form: Form, page: CodePage, bytes: &[u8], op: &mut Op) {
    let Ok(map) = ww::map(form, bytes) else {
        return;
    };
    match op {
        Op::Set {
            list,
            row,
            column,
            also,
            was,
            ..
        } => {
            let Some((l, &start)) =
                (map.list(list).ok()).and_then(|l| Some((l, l.rows.get(*row)?)))
            else {
                return;
            };
            let shown = |key: &str| {
                let c = l.columns.iter().find(|c| c.key == key)?;
                Some(match ww::cell(bytes, start, c) {
                    Cell::Number(n) => n,
                    Cell::Text(t) => show_codepage(&t, page),
                })
            };
            let all: Option<Vec<String>> = std::iter::once(column.as_str())
                .chain(also.iter().map(|a| a.column.as_str()))
                .map(shown)
                .collect();
            *was = all.unwrap_or_default();
        }
        Op::Rename { names, at, was, .. } => {
            *was = (map.name_list(names).ok())
                .and_then(|l| l.slots.get(*at).copied())
                .map(|slot| show_codepage(ww::slot_text(bytes, slot), page));
        }
        _ => {}
    }
}
