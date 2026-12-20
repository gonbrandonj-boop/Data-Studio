//! What a save proves of one edit, against the file as it was just before it: nothing changed but what the edit
//! owns. The file is cut by the walk ([`super::map`]) into the parts it knows (each list's count and rows, each name,
//! a field's heights, slots and layers) and what lies between them: bytes the reader passes over, values no list
//! names, padding. Every byte is in exactly one part.
//!
//! * Bytes between the parts never change.
//! * A row an edit does not own keeps every byte, with what it holds past its columns. Rows are told by their
//!   number before the edit: the rows an edit takes out are named by it, and exactly those go; a row added goes
//!   after the last.
//! * A value an edit sets holds what was typed, read again from the edited file: in a row the file had, and in a
//!   row or a name the edit added.
//! * A list holds the rows it held, more or fewer by exactly what the edit added or took, and no row names a file
//!   past the end of its names that did not before.
//!
//! Nothing here writes: a proof that fails is a save refused.

use std::ops::Range;

use super::{Column, Form, Kind, List, Map, NameList, WATER, map, read_u32, refuse, slot_text};
use crate::error::Result;

/// What one edit may change. Everything not named here must be as it was.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Allowed {
    pub heights: bool,
    pub slots: bool,
    /// A field's ground layers: their count and their records.
    pub layers: bool,
    /// By a list's key.
    pub lists: Vec<(String, Rows)>,
    /// By a name list's key.
    pub names: Vec<(String, Names)>,
}

impl Allowed {
    /// The rows of list `key`, to say what of them may change.
    pub fn rows(&mut self, key: &str) -> &mut Rows {
        let at = match self.lists.iter().position(|(k, _)| k == key) {
            Some(at) => at,
            None => {
                self.lists.push((key.to_owned(), Rows::default()));
                self.lists.len() - 1
            }
        };
        &mut self.lists[at].1
    }

    /// The names of list `key`, to say what of them may change.
    pub fn names(&mut self, key: &str) -> &mut Names {
        let at = match self.names.iter().position(|(k, _)| k == key) {
            Some(at) => at,
            None => {
                self.names.push((key.to_owned(), Names::default()));
                self.names.len() - 1
            }
        };
        &mut self.names[at].1
    }
}

/// What an edit may change of one list's rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rows {
    /// A value of one row, by the row's number before the edit and its column's key; with the bytes it must hold
    /// after (a number as stored, a text to its end), when the edit says them.
    pub cells: Vec<(usize, String, Option<Vec<u8>>)>,
    /// Columns that may change in any row: the height of every place that follows the ground.
    pub columns: Vec<String>,
    /// Rows put after the last: exactly these, in their order.
    pub added: Vec<Added>,
    /// Rows taken out, by their number before the edit: exactly these. Those that stay keep their order and every
    /// byte.
    pub gone: Vec<usize>,
}

/// A row an edit puts after the last of its list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Added {
    /// A value of it by its column's key, with the bytes it must hold (a number as stored, a text to its end);
    /// none: the edit sets it, and what it holds is not said here (a height the ground gives).
    pub cells: Vec<(String, Option<Vec<u8>>)>,
    /// The whole row as the edit means it, when it says so: the row is this long, and holds these bytes wherever
    /// `cells` names no value.
    pub rest: Option<Vec<u8>>,
}

/// What an edit may change of one list of names.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    /// A name changed in its slot, with the name it must hold after, when the edit says it.
    pub changed: Vec<(usize, Option<Vec<u8>>)>,
    /// Names put after the last: exactly these, in their order, each alone in its 256 bytes.
    pub added: Vec<Vec<u8>>,
    /// The last name is taken out.
    pub last_removed: bool,
}

/// The bytes a value of `kind` takes in its row; 0 for a counted tail, which runs to the row's end.
pub fn width(kind: Kind) -> usize {
    match kind {
        Kind::U8 => 1,
        Kind::U16 => 2,
        Kind::U32 | Kind::I32 | Kind::F32 => 4,
        Kind::Text => 256,
        Kind::Tail => 0,
    }
}

/// A file cut into its parts.
struct Cut {
    map: Map,
    /// What lies between the parts the walk knows, in the file's order.
    gaps: Vec<Range<usize>>,
    /// A field's heights, slots and layers.
    ground: Option<[Range<usize>; 3]>,
}

impl Cut {
    fn of(form: Form, bytes: &[u8]) -> Result<Self> {
        let map = map(form, bytes)?;
        let mut known: Vec<Range<usize>> = Vec::new();
        let mut ground = None;
        if let Some(h) = map.heights {
            let n = h.side * h.side;
            let water = (map.names.iter().find(|l| l.key == WATER))
                .and_then(|l| l.slots.first().copied())
                .ok_or_else(|| refuse("A field's water name was not found after its layers"))?;
            let parts = [
                h.at..h.at + n * 2,
                h.at + n * 2..h.at + n * 3,
                h.at + n * 3..water,
            ];
            known.extend(parts.iter().cloned());
            ground = Some(parts);
        }
        for l in &map.lists {
            // A list made without a count (a file's fog, its colours) has its count's offset at 0.
            if l.count_at != 0 {
                known.push(l.count_at..l.count_at + 4);
            }
            known.extend(l.rows.iter().zip(&l.ends).map(|(&a, &b)| a..b));
        }
        for l in &map.names {
            // The water name and the sky names are counted by nothing: their count's offset is their first slot's.
            if l.slots.first() != Some(&l.count_at) {
                known.push(l.count_at..l.count_at + 4);
            }
            known.extend(l.slots.iter().map(|&s| s..s + 256));
        }
        known.sort_by_key(|r| (r.start, r.end));
        let (mut gaps, mut at) = (Vec::new(), 0);
        for r in &known {
            if r.start < at || r.end < r.start || r.end > bytes.len() {
                return Err(refuse(format!(
                    "The file's bytes {} to {} are named twice, or lie outside it: its layout cannot be accounted \
                     for byte by byte",
                    r.start, r.end
                )));
            }
            if r.start > at {
                gaps.push(at..r.start);
            }
            at = r.end;
        }
        if at < bytes.len() {
            gaps.push(at..bytes.len());
        }
        Ok(Self { map, gaps, ground })
    }
}

/// What the walk accounts for in a file: how many rows and names it knows, and how many bytes lie between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accounted {
    pub rows: usize,
    pub names: usize,
    /// Bytes of no part the walk names: kept where they are by every edit.
    pub between: usize,
}

/// Proves that every byte of `bytes` is in exactly one part of its layout, so that rows can be added to it and
/// taken out with nothing else moved. A file this fails for takes values only.
pub fn accounted(form: Form, bytes: &[u8]) -> Result<Accounted> {
    let cut = Cut::of(form, bytes)?;
    Ok(Accounted {
        rows: cut.map.lists.iter().map(|l| l.rows.len()).sum(),
        names: cut.map.names.iter().map(|l| l.slots.len()).sum(),
        between: cut.gaps.iter().map(|r| r.len()).sum(),
    })
}

/// Proves that from `before` to `after` nothing changed but what `allowed` names, and that what it names holds what
/// the edit meant. The words of the first thing found otherwise.
pub fn prove(form: Form, before: &[u8], after: &[u8], allowed: &Allowed) -> Result<()> {
    let (a, b) = (Cut::of(form, before)?, Cut::of(form, after)?);
    // Each stretch between the parts is the stretch it was, between the same parts: no edit makes one, takes one out
    // or moves a byte from one to the next.
    if a.gaps.len() != b.gaps.len() {
        return Err(refuse(format!(
            "the file holds {} stretches of bytes the studio does not read, and held {}: such bytes are kept as \
             they are",
            b.gaps.len(),
            a.gaps.len()
        )));
    }
    for (was, now) in a.gaps.iter().zip(&b.gaps) {
        if before[was.clone()] != after[now.clone()] {
            let at = (now.clone().zip(was.clone()))
                .find(|&(n, w)| after[n] != before[w])
                .map_or(now.start, |(n, _)| n);
            return Err(refuse(format!(
                "a byte the studio does not read changed (byte {at} of the edited file): such bytes are kept as \
                 they are"
            )));
        }
    }
    match (&a.ground, &b.ground) {
        (None, None) => {}
        (Some(was), Some(now)) => {
            let parts = [
                ("heights", allowed.heights),
                ("ground slots", allowed.slots),
                ("ground layers", allowed.layers),
            ];
            for (k, (what, may)) in parts.into_iter().enumerate() {
                if !may && before[was[k].clone()] != after[now[k].clone()] {
                    return Err(refuse(format!(
                        "the field's {what} changed, and the edit does not own them"
                    )));
                }
            }
        }
        _ => return Err(refuse("the file is a field on one side only")),
    }
    let keys = |m: &Map| -> (Vec<&str>, Vec<&str>) {
        (
            m.lists.iter().map(|l| l.key).collect(),
            m.names.iter().map(|l| l.key).collect(),
        )
    };
    if keys(&a.map) != keys(&b.map) {
        return Err(refuse("the file does not hold the lists it held"));
    }
    for (was, now) in a.map.lists.iter().zip(&b.map.lists) {
        let rule = allowed.lists.iter().find(|(k, _)| k == was.key);
        rows(was, now, (before, after), rule.map(|r| &r.1))?;
    }
    for (was, now) in a.map.names.iter().zip(&b.map.names) {
        let rule = allowed.names.iter().find(|(k, _)| k == was.key);
        names(was, now, (before, after), rule.map(|r| &r.1))?;
    }
    // No row names a file past the end of its names that did not before the edit.
    for (was, now) in a.map.lists.iter().zip(&b.map.lists) {
        let (lost_before, lost_after) = (lost(&a.map, was, before), lost(&b.map, now, after));
        if lost_after > lost_before {
            return Err(refuse(format!(
                "{} of the rows of {} name a file past the end of their names; {} did before the edit",
                lost_after, now.label, lost_before
            )));
        }
    }
    Ok(())
}

/// How many rows of `list` name a file its name list does not hold.
fn lost(map: &Map, list: &List, bytes: &[u8]) -> usize {
    let (Some(names), Some(file)) = (
        list.names.and_then(|k| map.name_list(k).ok()),
        list.columns.iter().find(|c| c.key == "file"),
    ) else {
        return 0;
    };
    (list.rows.iter())
        .filter(|&&row| read_u32(bytes, row + file.at) >= names.slots.len())
        .count()
}

fn rows(
    was: &List,
    now: &List,
    (before, after): (&[u8], &[u8]),
    rule: Option<&Rows>,
) -> Result<()> {
    let none = Rows::default();
    let rule = rule.unwrap_or(&none);
    let mut gone = rule.gone.clone();
    gone.sort_unstable();
    gone.dedup();
    if let Some(&past) = gone.last().filter(|&&g| g >= was.rows.len()) {
        return Err(refuse(format!(
            "the edit takes row {} out of {}, which held {} rows",
            past + 1,
            was.label,
            was.rows.len()
        )));
    }
    let stay = was.rows.len() - gone.len();
    if now.rows.len() != stay + rule.added.len() {
        return Err(refuse(format!(
            "{} holds {} rows after the edit: {} were meant",
            now.label,
            now.rows.len(),
            stay + rule.added.len()
        )));
    }
    // Each row that stays, by its number before the edit, is the row at its place among those that stay.
    let staying = (0..was.rows.len()).filter(|i| gone.binary_search(i).is_err());
    for (k, i) in staying.enumerate() {
        let (a, b) = (
            &before[was.rows[i]..was.ends[i]],
            &after[now.rows[k]..now.ends[k]],
        );
        row(was, i, (a, b), rule)?;
    }
    for (n, added) in rule.added.iter().enumerate() {
        let k = stay + n;
        added_row(now, k, &after[now.rows[k]..now.ends[k]], added)?;
    }
    Ok(())
}

/// Whether the value of column `c` in the row `now` is `want`: a number as stored, a text to its end.
fn holds(c: &Column, now: &[u8], want: &[u8]) -> bool {
    match c.kind {
        Kind::Text => now.len() >= c.at + 256 && slot_text(now, c.at) == want,
        Kind::Tail => now.get(c.at..c.at + 4).is_some_and(|n| {
            let n = u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
            now.get(c.at + 4..c.at + 4 + n) == Some(want)
        }),
        _ => now.get(c.at..c.at + want.len()) == Some(want),
    }
}

/// Row `k` of the list as it is, a row the edit added: each value it said holds it, and the row is the row it meant
/// wherever it said a whole one.
fn added_row(list: &List, k: usize, now: &[u8], added: &Added) -> Result<()> {
    let place = || format!("row {} of {}, which the edit added", k + 1, list.label);
    let mut named: Vec<Range<usize>> = Vec::new();
    for (key, want) in &added.cells {
        let c = (list.columns.iter().find(|c| c.key == key))
            .ok_or_else(|| refuse(format!("{} has no value {key}", list.label)))?;
        named.push(match width(c.kind) {
            0 => c.at..now.len().max(c.at),
            wide => c.at..c.at + wide,
        });
        if want.as_ref().is_some_and(|want| !holds(c, now, want)) {
            return Err(refuse(format!(
                "{}: {} does not hold the value the edit set",
                place(),
                c.label
            )));
        }
    }
    let Some(rest) = &added.rest else {
        return Ok(());
    };
    if rest.len() != now.len() {
        return Err(refuse(format!(
            "{} is {} bytes, and the edit meant a row of {}",
            place(),
            now.len(),
            rest.len()
        )));
    }
    match (0..now.len()).find(|at| now[*at] != rest[*at] && !named.iter().any(|r| r.contains(at))) {
        Some(at) => Err(refuse(format!(
            "{}: its byte {at} is not what the edit meant",
            place()
        ))),
        None => Ok(()),
    }
}

/// Row `i` as it was and as it is: only the values `rule` names differ, and each holds what it was meant to.
fn row(list: &List, i: usize, (was, now): (&[u8], &[u8]), rule: &Rows) -> Result<()> {
    let cells: Vec<&(usize, String, Option<Vec<u8>>)> =
        rule.cells.iter().filter(|c| c.0 == i).collect();
    if was == now && cells.iter().all(|c| c.2.is_none()) {
        return Ok(());
    }
    let place = || format!("row {} of {}", i + 1, list.label);
    let mut owned = Vec::new();
    for key in (rule.columns.iter()).chain(cells.iter().map(|c| &c.1)) {
        match list.columns.iter().find(|c| c.key == key) {
            Some(c) => owned.push(c),
            // A column of all rows that this list does not have: nothing of it is owned.
            None if rule.columns.contains(key) => {}
            None => return Err(refuse(format!("{} has no value {key}", list.label))),
        }
    }
    // A counted tail is the last value of its row: the row may be longer or shorter after it is set.
    let tail = owned.iter().find(|c| c.kind == Kind::Tail).map(|c| c.at);
    let end = match tail {
        Some(at) if at <= was.len() && at <= now.len() => at,
        Some(_) => return Err(refuse(format!("{}: its text does not lie in it", place()))),
        None if was.len() == now.len() => was.len(),
        None => {
            return Err(refuse(format!(
                "{} is {} bytes after the edit and was {}",
                place(),
                now.len(),
                was.len()
            )));
        }
    };
    if let Some(at) = (0..end).find(|&at| {
        was[at] != now[at]
            && !owned
                .iter()
                .any(|c| (c.at..c.at + width(c.kind)).contains(&at))
    }) {
        return Err(refuse(format!(
            "{}: its byte {at} changed, and the edit does not own it",
            place()
        )));
    }
    for (_, key, want) in cells {
        let (Some(want), Some(c)) = (want, list.columns.iter().find(|c| c.key == key)) else {
            continue;
        };
        if !holds(c, now, want) {
            return Err(refuse(format!(
                "{}: {} does not hold the value the edit set",
                place(),
                c.label
            )));
        }
    }
    Ok(())
}

fn names(
    was: &NameList,
    now: &NameList,
    (before, after): (&[u8], &[u8]),
    rule: Option<&Names>,
) -> Result<()> {
    let none = Names::default();
    let rule = rule.unwrap_or(&none);
    let Some(kept) = was.slots.len().checked_sub(usize::from(rule.last_removed)) else {
        return Err(refuse(format!(
            "the edit takes the last name out of {}, which held none",
            was.label
        )));
    };
    if now.slots.len() != kept + rule.added.len() {
        return Err(refuse(format!(
            "{} holds {} names after the edit and held {}: {} were meant",
            now.label,
            now.slots.len(),
            was.slots.len(),
            kept + rule.added.len()
        )));
    }
    // A name the edit added is alone in its 256 bytes: the name, then zeros.
    for (n, want) in rule.added.iter().enumerate() {
        let slot = &after[now.slots[kept + n]..now.slots[kept + n] + 256];
        if slot_text(slot, 0) != want.as_slice()
            || slot[want.len().min(256)..].iter().any(|&b| b != 0)
        {
            return Err(refuse(format!(
                "name {} of {}, which the edit added, does not hold the name it set",
                kept + n + 1,
                now.label
            )));
        }
    }
    for i in 0..kept {
        let (a, b) = (
            &before[was.slots[i]..was.slots[i] + 256],
            &after[now.slots[i]..now.slots[i] + 256],
        );
        let change = rule.changed.iter().find(|c| c.0 == i);
        if a != b && change.is_none() {
            return Err(refuse(format!(
                "name {} of {} changed, and the edit does not own it",
                i + 1,
                now.label
            )));
        }
        if let Some((_, Some(want))) = change
            && slot_text(b, 0) != want.as_slice()
        {
            return Err(refuse(format!(
                "name {} of {} does not hold the name the edit set",
                i + 1,
                now.label
            )));
        }
    }
    Ok(())
}
