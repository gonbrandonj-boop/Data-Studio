//! The file rows of a `.wld` name, replaced by another: the Content Browser's "replace". A placement, an object, a
//! music zone or an ambient sound names its file by its index in the list's names, so the new file is looked for by
//! *name* in this map's own names (the client does not tell the case of letters) and gets a name after the last when
//! the map does not hold it yet, as [`super::add_place`] adds one: no other index moves, and an index of another map is
//! never taken for this one's. An effect names a sequence of the map's effect file by its number. Only the rows'
//! file cells change (and the one new name); every edit is read again by the client's reader, and a refused one
//! changes nothing.

use super::{Form, MAX_NAMES, check_name, edited, map, put_u32, refuse, row_of, slot, slot_text};
use crate::error::Result;

/// Sets the file of rows `rows` of list `list` (a placement list, the objects, the music zones, the sounds) to
/// `name`, or the sequence of effect rows to the number `name` is. `from`: the file (or sequence) every one of the
/// rows names now; a row that names another is not the row the edit was made for (rows were added or taken out since),
/// and the whole edit is refused. The file's index in the list's names (an effect's sequence), and whether its name
/// was added. Rows named twice count once; no row, or one the list does not have, is refused.
pub fn replace_file(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    rows: &[usize],
    from: &[u8],
    name: &[u8],
) -> Result<(usize, bool)> {
    let form = Form::World { episode8 };
    let before = map(form, bytes)?;
    let of = before.list(list)?;
    if rows.is_empty() {
        return Err(refuse("No row to replace was given"));
    }
    let mut at = Vec::with_capacity(rows.len());
    for &row in rows {
        at.push(row_of(of, row)?);
    }
    at.sort_unstable();
    at.dedup();
    let (key, label) = (of.key, of.label);
    let no_file = || {
        refuse(format!(
            "{label} name no file: only placements, objects, music zones, sounds and effects are replaced"
        ))
    };
    let cell = |key: &str| (of.columns.iter().find(|c| c.key == key)).ok_or_else(no_file);
    let other = |row: usize| {
        let n = of.rows.iter().position(|&r| r == row).unwrap_or_default();
        refuse(format!(
            "Row {n} of {label} does not name {} now: rows were added or taken out since. Nothing was replaced",
            String::from_utf8_lossy(from)
        ))
    };
    let named = |row: usize, column: usize| {
        (bytes.get(row + column..row + column + 4))
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if key == "effects" {
        let number = |text: &[u8]| {
            let text = std::str::from_utf8(text).unwrap_or_default().trim();
            text.parse().ok().filter(|s: &i32| *s >= 0).ok_or_else(|| {
                refuse(format!(
                    "An effect is replaced by a sequence's number, not {text:?}"
                ))
            })
        };
        let (was, sequence) = (number(from)?, number(name)?);
        let column = cell("sequence")?.at;
        if let Some(&row) = at.iter().find(|&&row| named(row, column) != Some(was)) {
            return Err(other(row));
        }
        edited(form, bytes, |b| {
            for &row in &at {
                b[row + column..row + column + 4].copy_from_slice(&sequence.to_le_bytes());
            }
            Ok(())
        })?;
        return Ok((usize::try_from(sequence).unwrap_or_default(), false));
    }
    let names = before.name_list(of.names.ok_or_else(no_file)?)?;
    let column = cell("file")?.at;
    // A model is read as a file of the client; a music or sound name is only a reference.
    check_name(name, of.files)?;
    if name.is_empty() {
        return Err(refuse("The file to replace with needs its name"));
    }
    let at_name = |text: &[u8]| {
        (names.slots.iter()).position(|&s| slot_text(bytes, s).eq_ignore_ascii_case(text))
    };
    // A row names `from` when the name its number stands for is `from`, whatever the case of its letters: a list that
    // holds the name twice (two spellings) has rows of either number, and each is the file asked for.
    let names_from = |row: usize| {
        named(row, column)
            .and_then(|k| usize::try_from(k).ok())
            .and_then(|k| names.slots.get(k))
            .is_some_and(|&s| slot_text(bytes, s).eq_ignore_ascii_case(from))
    };
    if let Some(&row) = at.iter().find(|&&row| !names_from(row)) {
        return Err(other(row));
    }
    let found = at_name(name);
    if found.is_none() && names.slots.len() >= MAX_NAMES {
        return Err(refuse(format!(
            "{} holds the most names the client reads ({MAX_NAMES})",
            names.label
        )));
    }
    let index = found.unwrap_or(names.slots.len());
    // A new name's index must not be one a row the client passes over names: that row would then be shown
    // (`add_place`'s rule). The rows replaced here name it on purpose.
    let wakes = |row: usize| named(row, column).is_some_and(|m| usize::try_from(m) == Ok(index));
    if key == "objects"
        && found.is_none()
        && of.rows.iter().any(|&row| !at.contains(&row) && wakes(row))
    {
        return Err(refuse(format!(
            "A row of {label} that the client passes over names file {index}: a new file would get that number and \
             the client would show the row. Change that row's file in the Edit view first, or replace with a file the \
             list has"
        )));
    }
    let word = u32::try_from(index)
        .map_err(|_| refuse("too many"))?
        .to_le_bytes();
    let (names_at, names_n) = (names.count_at, names.slots.len());
    edited(form, bytes, |b| {
        // The rows first: the names come before the rows, so the rows' offsets hold until a name goes in.
        for &row in &at {
            b[row + column..row + column + 4].copy_from_slice(&word);
        }
        if found.is_none() {
            b.splice(
                names_at + 4 + names_n * 256..names_at + 4 + names_n * 256,
                slot(name),
            );
            put_u32(b, names_at, names_n + 1)?;
        }
        Ok(())
    })?;
    Ok((index, found.is_none()))
}
