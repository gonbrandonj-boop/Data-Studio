//! A `.wld`'s NPC rows. A row is 24 bytes: the type (U32 at 0), the id (U32 at 4), x/y/z (F32 at
//! 8-19) and 4 bytes the client passes over (20-23, the NPC's facing angle); then a U32
//! patrol point count and 12 bytes a point. The header counts the NPCs and their points together (the reader in
//! `world.rs`, the walk in `layout.rs`).
//!
//! An NPC goes only after the last, and only the last is taken out, so no other NPC's index moves. The middle remove
//! ([`remove_npc_at`]) moves every later NPC up a row: the studio asks it only for an NPC whose row of the server's
//! map goes in the same step (the owner's ruling of 2026-12-20; `map_edit_rows.rs` in the program). Every edit is
//! read again by the client's reader, and a refused one changes nothing.

use std::ops::Range;

use super::{Form, edited, map, put_u32, read_u32, refuse};
use crate::error::Result;

/// The reader's limit on the NPC header, NPCs and patrol points together.
pub const MAX_NPC_HEADER: usize = 100_000;
/// Type, id, x/y/z and the angle: a row's bytes before its patrol count.
const FIXED: usize = 24;
/// A patrol point: x/y/z.
const POINT: usize = 12;

/// Where a file's NPC list lies: its header's offset and value, each row's bytes, and the byte after the last.
struct Npcs {
    count_at: usize,
    header: usize,
    rows: Vec<Range<usize>>,
    end: usize,
}

fn npcs(form: Form, bytes: &[u8]) -> Result<Npcs> {
    let m = map(form, bytes)?;
    let list = m.list("npcs")?;
    let mut end = list.count_at + 4;
    let mut rows = Vec::with_capacity(list.rows.len());
    for &at in &list.rows {
        end = at + FIXED + 4 + read_u32(bytes, at + FIXED) * POINT;
        rows.push(at..end);
    }
    Ok(Npcs {
        count_at: list.count_at,
        header: read_u32(bytes, list.count_at),
        rows,
        end,
    })
}

/// Appends a new NPC after the last: `kind`, `id` and `position` (its first server point, as the server map holds them),
/// `angle` at bytes 20-23 (its first server point's angle, `svmap::Npc.points[0][3]`), a patrol
/// count of 0 and no points. The header goes up by 1. The new row's index.
pub fn append_npc(
    episode8: bool,
    bytes: &mut Vec<u8>,
    kind: u32,
    id: u32,
    position: [f32; 3],
    angle: f32,
) -> Result<usize> {
    // The client passes over these 4 bytes, so its reader cannot catch a bad value: the writer refuses it.
    if !angle.is_finite() {
        return Err(refuse(format!(
            "The NPC's facing angle is {angle}, not a number the client holds. Nothing was changed."
        )));
    }
    let mut row = Vec::with_capacity(FIXED + 4);
    row.extend(kind.to_le_bytes());
    row.extend(id.to_le_bytes());
    for v in position.into_iter().chain([angle]) {
        row.extend(v.to_le_bytes());
    }
    row.extend(0u32.to_le_bytes());
    append(Form::World { episode8 }, bytes, &row, 0)
}

/// Appends a whole NPC row after the last (an undo of a remove): exactly 24 + 4 + 12
/// x n bytes, n its own patrol count at 24. Any other length is refused. The header goes up by 1 + n. The new row's
/// index.
pub fn append_npc_row(episode8: bool, bytes: &mut Vec<u8>, row: &[u8]) -> Result<usize> {
    let points = (row.get(FIXED..FIXED + 4))
        .map(|w| read_u32(w, 0))
        .ok_or_else(|| {
            refuse(format!(
                "An NPC row holds at least {} bytes; this one holds {}. Nothing was changed.",
                FIXED + 4,
                row.len()
            ))
        })?;
    if points >= MAX_NPC_HEADER {
        return Err(refuse(format!(
            "This NPC row names {points} patrol points; the client reads fewer than {MAX_NPC_HEADER}. Nothing was \
             changed."
        )));
    }
    let size = FIXED + 4 + points * POINT;
    if row.len() != size {
        return Err(refuse(format!(
            "An NPC row with {points} patrol points holds {size} bytes; this one holds {}. Nothing was changed.",
            row.len()
        )));
    }
    append(Form::World { episode8 }, bytes, row, points)
}

/// `row` (with `points` patrol points) after the last NPC; refused before anything is written past the reader's limit.
fn append(form: Form, bytes: &mut Vec<u8>, row: &[u8], points: usize) -> Result<usize> {
    let before = npcs(form, bytes)?;
    let header = before.header + 1 + points;
    if header > MAX_NPC_HEADER {
        return Err(refuse(format!(
            "The NPC list would count {header} NPCs and patrol points; the client reads at most {MAX_NPC_HEADER}. \
             Nothing was changed."
        )));
    }
    edited(form, bytes, |b| {
        // The header comes before the rows, so its offset holds.
        b.splice(before.end..before.end, row.iter().copied());
        put_u32(b, before.count_at, header)
    })?;
    Ok(before.rows.len())
}

/// Takes out the last NPC with its patrol points: no other index moves. Its whole bytes.
pub fn remove_last_npc(episode8: bool, bytes: &mut Vec<u8>) -> Result<Vec<u8>> {
    let form = Form::World { episode8 };
    let last = npcs(form, bytes)?.rows.len().checked_sub(1);
    let last =
        last.ok_or_else(|| refuse("This map has no NPC to take out. Nothing was changed."))?;
    remove(form, bytes, last)
}

/// Takes out NPC `k` with its patrol points; every later NPC moves up one index. Its whole bytes.
///
/// The caller's to hold: asked only together with the server map's row of the same NPC.
pub fn remove_npc_at(episode8: bool, bytes: &mut Vec<u8>, k: usize) -> Result<Vec<u8>> {
    remove(Form::World { episode8 }, bytes, k)
}

fn remove(form: Form, bytes: &mut Vec<u8>, k: usize) -> Result<Vec<u8>> {
    let before = npcs(form, bytes)?;
    let span = before.rows.get(k).cloned().ok_or_else(|| {
        refuse(format!(
            "The NPC list has no row k = {k} (rows count from 0): it holds {}. Nothing was changed.",
            before.rows.len()
        ))
    })?;
    let row = bytes[span.clone()].to_vec();
    let points = (row.len() - FIXED - 4) / POINT;
    // The reader keeps the header the sum of every row's 1 + points.
    let header = (before.header.checked_sub(1 + points))
        .ok_or_else(|| refuse("The NPC header counts fewer than its rows. Nothing was changed."))?;
    edited(form, bytes, |b| {
        put_u32(b, before.count_at, header)?;
        b.drain(span);
        Ok(())
    })?;
    Ok(row)
}

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
