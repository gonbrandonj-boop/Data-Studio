//! Monsters in each episode's form. `Monster\Monster.SData` holds a count, then per monster a
//! name and 31 bytes in Episodes 4, 5 and 6 (the client ignores
//! the bytes after the last record), and the 31 then its colour in Episode 8's legacy file: 36 bytes,
//! `colortype`, `colorhue` (a word), `colorsaturation`, `colorlight` ([`super::monster`]). Episode 8's BinarySData
//! holds them as DBMonsterData with six text files ([`db`]). A monster's id is its row.
//!
//! 31 -> 36: the 31 bytes stay in place (1,474 of the 1,777 rows EP6 and EP8 share have the same 31), and each
//! monster gets the colour the client draws a monster without one with, 1, 0, 50, 0. 36 -> 31: a colour other than
//! that is listed by field and monster before anything is written. Names and the 31 bytes are kept as stored; the
//! bytes after the last record stay in a 31-byte file.

use std::collections::HashSet;

use super::episode::{Change, Episode, Form, Lost, Target, promised};
use super::fields::{Slot, read_int};
use super::monster::{COLOUR, COLOUR_SLOTS, MonsterFile, NEW_COLOUR, TAIL};
use super::{Kind, Output, envelope, file, plain};
use crate::error::{FormatError, Result};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;

mod db;

/// Episode 8's legacy file, the one of 36 bytes a record.
const WIDE: &str = "ep8";
/// Episode 8's BinarySData: DBMonsterData with its six text files.
const DB: &str = "ep8-db";

pub(super) const TARGETS: &[Target] = &[
    Target {
        id: "ep4",
        label: "Episode 4 (Monster.SData, 31 bytes a record)",
        episode: Episode::Ep4,
        file: "Monster.SData",
        note: None,
    },
    Target {
        id: "ep5",
        label: "Episode 5 (Monster.SData, 31 bytes a record, as Episode 4's)",
        episode: Episode::Ep5,
        file: "Monster.SData",
        note: None,
    },
    Target {
        id: "ep6",
        label: "Episode 6 (Monster.SData, 31 bytes a record, as Episode 4's)",
        episode: Episode::Ep6,
        file: "Monster.SData",
        note: None,
    },
    Target {
        id: WIDE,
        label: "Episode 8, legacy file (Monster.SData, 36 bytes a record with the colour)",
        episode: Episode::Ep8,
        file: "Monster.SData",
        note: None,
    },
    Target {
        id: DB,
        label: "Episode 8, BinarySData (DBMonsterData with its six text files)",
        episode: Episode::Ep8,
        file: "DBMonsterData.SData",
        note: Some("written over Episode 8's own files, which you choose"),
    },
];

/// The colour's fields: name, place in its five bytes, width.
fn colour_fields() -> impl Iterator<Item = (&'static str, usize, usize)> {
    COLOUR_SLOTS.iter().filter_map(|&(name, slot)| match slot {
        Slot::Int { at, width } => Some((name, at, width)),
        Slot::List { .. } => None,
    })
}

/// Per colour field, the monsters (ids) whose value is not the one the game draws without a colour: what a 31-byte
/// record cannot hold.
fn other_colours(file: &MonsterFile) -> Vec<(&'static str, Vec<String>)> {
    let field = |(name, at, width): (&'static str, usize, usize)| {
        let drawn = read_int(&NEW_COLOUR, at, width);
        let colours = file.colours.iter().enumerate();
        let other = colours.filter(|(_, c)| read_int(&c[..], at, width) != drawn);
        let rows: Vec<String> = other.map(|(id, _)| id.to_string()).collect();
        (!rows.is_empty()).then_some((name, rows))
    };
    colour_fields().filter_map(field).collect()
}

/// The lines of [`other_colours`].
fn colour_lines(colours: &[(&str, Vec<String>)]) -> Vec<Lost> {
    let words = |name: &str| {
        let (_, at, width) = colour_fields().find(|f| f.0 == name).unwrap_or_default();
        let drawn = read_int(&NEW_COLOUR, at, width);
        format!("{name} (a 31-byte record has no colour; the game draws {drawn})")
    };
    colours
        .iter()
        .map(|(name, rows)| Lost::monsters(words(name), rows.clone()))
        .collect()
}

/// What a 36-byte target holds and a 31-byte table lacks: the colour the game draws without one.
fn filled(file: &MonsterFile, wide: bool) -> Vec<String> {
    if !wide || !file.colours.is_empty() || file.monsters.is_empty() {
        return Vec::new();
    }
    vec![
        "colour 1, 0, 50, 0 (colortype, colorhue, colorsaturation, colorlight) in every monster: what the game draws \
         a monster without a colour with; a 31-byte record has none"
            .to_owned(),
    ]
}

/// Refuses `written` when the studio, opening it and `source` as tables, finds another value anywhere but the listed
/// colour fields of the listed monsters (as `file::nothing_lost` compares).
fn promised_tables(source: &[u8], written: &[u8], colours: &[(&str, Vec<String>)]) -> Result<()> {
    let (layouts, page) = (legacy_layout::store()?, CodePage::default());
    let open = |bytes: &[u8]| -> Result<TableDocument> {
        let (table, _) = file::open("Monster.SData", bytes, LAYOUT, &layouts, page)?;
        TableDocument::decode(&table, &layouts)
    };
    let (a, b) = (open(source)?, open(written)?);
    let mut differences = Vec::new();
    file::differences(&a.schema, &a.root, &b.root, "", &mut differences)?;
    let allowed: HashSet<String> = colours
        .iter()
        .flat_map(|(name, rows)| rows.iter().map(move |id| format!("monsters[{id}] {name}")))
        .collect();
    promised("Monster.SData", &differences, |d| allowed.contains(d))
}

/// The bytes a record of `target`'s Monster.SData has; `None` for Episode 8's BinarySData or another id.
pub(super) fn row_of(target: &str) -> Option<usize> {
    match target {
        DB => None,
        WIDE => Some(TAIL + COLOUR),
        _ => TARGETS.iter().any(|t| t.id == target).then_some(TAIL),
    }
}

/// The [`Form`] of `source`: 31 bytes a record, Episodes 4, 5 and 6's, or 36, Episode 8's legacy file;
/// Episode 8's BinarySData has no one row.
pub(super) fn form(source: &[(String, Vec<u8>)]) -> Option<Form> {
    if db::is_db(source) {
        return Some(Form {
            row: None,
            levels: None,
            targets: vec![DB],
        });
    }
    let [(_, bytes)] = source else { return None };
    let file = MonsterFile::parse(&plain(Kind::Monster, bytes).ok()?).ok()?;
    let row = if file.colours.is_empty() {
        TAIL
    } else {
        TAIL + COLOUR
    };
    let same = TARGETS.iter().filter(|t| row_of(t.id) == Some(row));
    Some(Form {
        row: Some(row),
        levels: None,
        targets: same.map(|t| t.id).collect(),
    })
}

/// The files `target` is written over (Episode 8's BinarySData's seven).
pub(super) fn base_of(target: &str) -> Vec<String> {
    match target {
        DB => db::base_names(),
        _ => Vec::new(),
    }
}

/// The monster table `source` (one file, Monster.SData, or Episode 8's DBMonsterData with its text file) in `target`'s
/// form, in the envelope when `sealed`; Episode 8's BinarySData is written over `base` ([`db`]).
pub(super) fn change(
    source: &[(String, Vec<u8>)],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    if db::is_db(source) {
        if target.id == DB {
            return Err(FormatError::invalid(
                "the table is already Episode 8's BinarySData",
            ));
        }
        let (file, mut lost) = db::from_db(source)?;
        let mut made = changed(&file.write(), target, sealed, base)?;
        lost.append(&mut made.lost);
        return Ok(Change {
            lost,
            same: false,
            fields: Vec::new(),
            ..made
        });
    }
    let [(_, bytes)] = source else {
        return Err(FormatError::invalid(
            "a monster table is one file, Monster.SData",
        ));
    };
    changed(bytes, target, sealed, base)
}

/// One Monster.SData, `bytes`, in `target`'s form.
fn changed(
    bytes: &[u8],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    let body = plain(Kind::Monster, bytes)?;
    let file = MonsterFile::parse(&body)?;
    let rest = &body[file.write().len()..];
    // The record count's high word, which the game does not read: kept in the same
    // form, listed in another.
    let high = body.get(2..4).filter(|word| *word != [0, 0]);
    let count = high.map(|word| {
        let what = format!(
            "the high word of the record count, {} (the game reads only the low word; the new file has 0 there)",
            u16::from_le_bytes([word[0], word[1]])
        );
        Lost::of(what, Vec::new())
    });
    if target.id == DB {
        let mut made = db::to_db(&file, rest, base)?;
        made.lost.extend(count);
        return Ok(made);
    }
    let wide = target.id == WIDE;
    let made = file.with_width(wide);
    let colours = if wide {
        Vec::new()
    } else {
        other_colours(&file)
    };
    let mut lost = colour_lines(&colours);
    // A 36-byte body with bytes after its last record does not read as 36 bytes a record (`MonsterFile::parse`).
    let kept = if wide { &[][..] } else { rest };
    if kept.len() < rest.len() {
        let what = format!(
            "{} bytes after the last monster (a 36-byte file has no place for them)",
            rest.len()
        );
        lost.push(Lost::of(what, Vec::new()));
    }
    let mut out = made.write();
    out.extend_from_slice(kept);
    let same = file.colours.is_empty() != wide;
    match high {
        Some(word) if same => out[2..4].copy_from_slice(word),
        _ => lost.extend(count),
    }
    if same && out != body {
        return Err(FormatError::invalid(
            "Monster.SData does not write back as it was read, so nothing was made",
        ));
    }
    let written = if sealed { envelope::seal(&out)? } else { out };
    // Read again in the target's form: its width (unless it holds no monster), its records, the bytes after them.
    let again = plain(Kind::Monster, &written)?;
    let read = MonsterFile::parse(&again)?;
    let width = made.monsters.is_empty() || read.colours.is_empty() != wide;
    if !width || read != made || again[read.write().len()..] != *kept {
        return Err(FormatError::invalid(
            "Monster.SData does not read back as written, so nothing was made",
        ));
    }
    promised_tables(bytes, &written, &colours)?;
    Ok(Change {
        outputs: vec![Output {
            name: target.file.to_owned(),
            bytes: written,
        }],
        lost,
        filled: filled(&file, wide),
        same,
        fields: Vec::new(),
    })
}

#[cfg(test)]
mod db_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
