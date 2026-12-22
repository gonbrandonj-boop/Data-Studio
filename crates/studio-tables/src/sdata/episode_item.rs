//! Items in each episode's form: Episode 4's and 5's records of 81 bytes, Episode 6's and 8's
//! legacy 134, and shStudio's Episode 6 record of 132, each changed into another through Episode 6.4's 134
//! ([`item_ep5::wide`] gives the 81's places in it). The file's groups, record counts, texts and the bytes after its
//! last record stay as they are; only the records change shape.
//!
//! The 132-byte record comes from shStudio's own reader alone (the one exception to taking the original game as the
//! authority; `shStudio2.exe`, sha256 e161f258...7768, read statically, never run). Its format menu (built at
//! `0x4A3880`) offers "Episo 5 format (82 bytes per row)" (id 0xE402, text `0x53CDD0`), "Episo 6 format (132 bytes per
//! row)" (0xE403, `0x53CDF4`) and "Episo 6.2 format (134 bytes per row)" (0xE404, `0x53CE18`); its command handler
//! `0x4B6A60` sets the version 0x500, 0x600 or 0x620 (`0x4B6AAA`, `0x4B6AC4`, `0x4B6ADE`). The file reader `0x4284D0`
//! walks the same frame as [`ItemFile`]: a dword group count (`0x428535`), a dword count a group (`0x428548`), each
//! record read by `0x428010`. That record reader takes the two texts (`0x42804F`, `0x428058`) and then, field by field,
//! the bytes of Episode 6.4's record, but: the word at 134's bytes 30-31 (`word24`) only when the version is 0x620 or
//! more (`0x42819B`-`0x4281A4`); the attack range as one byte below 0x600 (`0x4281DB`), else as a word (`0x428231`); and
//! the 50 bytes from 134's byte 84 only from 0x600 (`0x428393`-`0x42845E`). Its writer `0x4289CD` mirrors it
//! (`0x428BCB`, `0x428C12`, `0x428DDF`). So 0x600's record is 132 bytes, the 134 without bytes 30-31; and 0x500's is
//! 81, the bytes of Episode 5.4's record in the same order: the "82 bytes" is the menu's word only, and Episode 5's
//! form here is that 81-byte one. The file's order only: shStudio's 0x500 reader widens
//! 81's bytes 28-29 to 134's bytes 28-29, while `item_ep5::wide` puts them at 30-31 (`word24`), which real Episode 6
//! data backs on all 15,407 named items shared with Episode 5. shStudio also adds 256 to a one-byte range of
//! types 44 and 100 when it reads one (`0x4281F8`-`0x428228`); the studio keeps the game's rule, the byte as stored
//! (`CH:578`).

use std::collections::HashMap;

use super::episode::{Change, Episode, Fared, Form, Lost, SHSTUDIO, Target, promised};
use super::episode_fields::{Forms, as_columns, fared};
use super::fields::{Slot, count};
use super::item::{EP54_RECORD, EP64_RECORD, EP64_SLOTS, ItemFile, ItemRecord};
use super::{Kind, Output, envelope, ep8_tables, episode_db, file, item_ep5, plain};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;

/// shStudio's Episode 6 record (version 0x600): Episode 6.4's 134 without bytes 30-31.
pub(super) const STUDIO_RECORD: usize = 132;
/// Episode 8's BinarySData: DBItemData with its six text files.
const DB: &str = "ep8-db";

pub(super) const TARGETS: &[Target] = &[
    Target {
        id: "ep4",
        label: "Episode 4 (Item.SData, 81 bytes a record)",
        episode: Episode::Ep4,
        file: "Item.SData",
        note: None,
    },
    Target {
        id: "ep5",
        label: "Episode 5 (Item.SData, 81 bytes a record, as Episode 4's)",
        episode: Episode::Ep5,
        file: "Item.SData",
        note: None,
    },
    Target {
        id: "ep6-132",
        label: "Episode 6 (Item.SData, 132 bytes a record)",
        episode: Episode::Ep6,
        file: "Item.SData",
        note: Some(SHSTUDIO),
    },
    Target {
        id: "ep6",
        label: "Episode 6 (Item.SData, 134 bytes a record)",
        episode: Episode::Ep6,
        file: "Item.SData",
        note: None,
    },
    Target {
        id: "ep8",
        label: "Episode 8, legacy file (Item.SData, 134 bytes a record)",
        episode: Episode::Ep8,
        file: "Item.SData",
        note: None,
    },
    Target {
        id: DB,
        label: "Episode 8, BinarySData (DBItemData with its six text files)",
        episode: Episode::Ep8,
        file: "DBItemData.SData",
        note: Some("written over Episode 8's own files, which you choose"),
    },
];

/// The record an item file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Episode 4's and 5's 81 bytes.
    Old,
    /// shStudio's Episode 6 of 132.
    Studio,
    /// Episode 6.4's 134 (Episode 6, Episode 8's legacy file).
    Wide,
}

impl Shape {
    /// The order a body is tried in: as `ItemFile::parse`, then shStudio's.
    const ALL: [Self; 3] = [Self::Wide, Self::Old, Self::Studio];

    fn of(target: &Target) -> Self {
        match target.id {
            "ep4" | "ep5" => Self::Old,
            "ep6-132" => Self::Studio,
            _ => Self::Wide,
        }
    }

    fn record(self) -> usize {
        match self {
            Self::Old => EP54_RECORD,
            Self::Studio => STUDIO_RECORD,
            Self::Wide => EP64_RECORD,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Old => "an Episode 4 or 5 record (81 bytes)",
            Self::Studio => "an Episode 6 record (132 bytes)",
            Self::Wide => "Episode 6's record (134 bytes)",
        }
    }

    /// Where byte `at` of this record sits in Episode 6.4's 134.
    fn wide(self, at: usize) -> usize {
        match self {
            Self::Old => item_ep5::wide(at),
            Self::Studio if at >= 30 => at + 2,
            _ => at,
        }
    }

    fn places(self) -> impl Iterator<Item = usize> {
        (0..self.record()).map(move |at| self.wide(at))
    }

    /// The record's bytes at their places in 134; the places it has none of are 0.
    fn widened(self, fixed: &[u8]) -> Vec<u8> {
        let mut record = vec![0; EP64_RECORD];
        for (at, &byte) in fixed.iter().enumerate() {
            record[self.wide(at)] = byte;
        }
        record
    }

    /// A 134-byte record in this one: the bytes it has no place for are left out.
    fn narrowed(self, record: &[u8]) -> Vec<u8> {
        self.places().map(|at| record[at]).collect()
    }
}

/// `plain` walked as records of `record` bytes, as `ItemFile::parse` walks them; `None` when it does not walk.
fn walk(plain: &[u8], record: usize) -> Option<ItemFile> {
    let mut r = ByteReader::new(plain, "item.SData");
    let groups = r.u32().ok()? & 0xFF;
    let mut out = Vec::new();
    for _ in 0..groups {
        let n = count(&mut r, u32::MAX, record + 10).ok()?;
        let mut list = Vec::with_capacity(n);
        for _ in 0..n {
            let mut text = || {
                let len = count(&mut r, 65_536, 1).ok()?;
                Some(r.take(len).ok()?.to_vec())
            };
            let texts = [text()?, text()?];
            let fixed = r.take(record).ok()?.to_vec();
            list.push(ItemRecord { texts, fixed });
        }
        out.push(list);
    }
    Some(ItemFile {
        record,
        groups: out,
    })
}

/// The shape of `plain` and its items: the first of 134, 81 and 132 whose records end where it ends, else the first that
/// walks it (as `ItemFile::parse`, which leaves the bytes after the last record alone).
fn shaped(plain: &[u8]) -> Result<(Shape, ItemFile)> {
    let walked: Vec<(Shape, ItemFile)> = Shape::ALL
        .iter()
        .filter_map(|&shape| Some((shape, walk(plain, shape.record())?)))
        .collect();
    let whole = walked
        .iter()
        .position(|(_, f)| f.write().len() == plain.len());
    walked.into_iter().nth(whole.unwrap_or(0)).ok_or_else(|| {
        FormatError::invalid("Item.SData: its records are neither 134, 81 nor 132 bytes long")
    })
}

/// `file`, of records in `from`, with each record in `to`.
fn reshaped(file: &ItemFile, from: Shape, to: Shape) -> ItemFile {
    let item = |i: &ItemRecord| ItemRecord {
        texts: i.texts.clone(),
        fixed: to.narrowed(&from.widened(&i.fixed)),
    };
    ItemFile {
        record: to.record(),
        groups: file
            .groups
            .iter()
            .map(|g| g.iter().map(item).collect())
            .collect(),
    }
}

/// `plain` as Episode 6.4's items when it is shStudio's 132-byte form, and where its last record ends: so the editor
/// opens it with Episode 6's fields, `word24` 0.
pub(super) fn studio_as_wide(plain: &[u8]) -> Option<(ItemFile, usize)> {
    match shaped(plain).ok()? {
        (Shape::Studio, file) => {
            let end = file.write().len();
            Some((reshaped(&file, Shape::Studio, Shape::Wide), end))
        }
        _ => None,
    }
}

/// `body`, Episode 6.4's items, in shStudio's 132 bytes a record; what bytes 30-31 held is left out (the save's reading
/// again refuses it then).
pub(super) fn wide_as_studio(body: &[u8]) -> Result<Vec<u8>> {
    let file = walk(body, EP64_RECORD).ok_or_else(|| {
        FormatError::invalid("Item.SData: the table was not written in 134 bytes")
    })?;
    let mut out = reshaped(&file, Shape::Wide, Shape::Studio).write();
    out.extend_from_slice(&body[file.write().len()..]);
    Ok(out)
}

/// The name of byte `at` of the 134: the table's field, else the game's column with its bytes.
fn named(at: usize, columns: &[(String, usize, usize)]) -> String {
    let covers = |start: usize, width: usize| (start..start + width).contains(&at);
    let field = EP64_SLOTS.iter().find(|(_, slot)| match *slot {
        Slot::Int { at, width } => covers(at, width),
        Slot::List {
            at,
            stride,
            count,
            width,
        } => (0..count).any(|k| covers(at + k * stride, width)),
    });
    if let Some((name, _)) = field {
        return (*name).to_owned();
    }
    match columns
        .iter()
        .find(|(_, start, width)| covers(*start, *width))
    {
        Some((name, start, 1)) => format!("{name} (byte {start})"),
        Some((name, start, width)) => format!("{name} (bytes {start}-{})", start + width - 1),
        None => format!("byte {at}"),
    }
}

/// What `to` cannot hold of `file`'s records in `from`: per field, the items with a value there, in the record's order.
fn lost(file: &ItemFile, from: Shape, to: Shape) -> Vec<Lost> {
    let records = file.groups.iter().enumerate().flat_map(|(g, group)| {
        group.iter().enumerate().map(move |(i, item)| {
            let record = from.widened(&item.fixed);
            let kept = to.widened(&to.narrowed(&record));
            (format!("{}:{}", g + 1, i + 1), record, kept)
        })
    });
    differing(records)
}

/// Per field of the 134, the items (`row`, its record, the record that is kept) whose kept bytes are other there, in the
/// record's order.
pub(super) fn differing(
    records: impl IntoIterator<Item = (String, Vec<u8>, Vec<u8>)>,
) -> Vec<Lost> {
    let columns = ep8_tables::item_fields();
    let mut fields: HashMap<String, (usize, Vec<String>)> = HashMap::new();
    for (row, record, kept) in records {
        for at in (0..EP64_RECORD).filter(|&at| kept[at] != record[at]) {
            let (_, rows) = fields
                .entry(named(at, &columns))
                .or_insert_with(|| (at, Vec::new()));
            if rows.last() != Some(&row) {
                rows.push(row.clone());
            }
        }
    }
    let mut lost: Vec<(usize, Lost)> = fields
        .into_iter()
        .map(|(what, (at, rows))| (at, Lost::of(what, rows)))
        .collect();
    lost.sort_by_key(|(at, _)| *at);
    lost.into_iter().map(|(_, l)| l).collect()
}

/// `28-29, 35, 84-133`.
fn ranges(places: &[usize]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < places.len() {
        let start = places[at];
        while at + 1 < places.len() && places[at + 1] == places[at] + 1 {
            at += 1;
        }
        out.push(match places[at] {
            end if end == start => start.to_string(),
            end => format!("{start}-{end}"),
        });
        at += 1;
    }
    out.join(", ")
}

/// What `to` holds and `from` has no place for: 0 in every item, as the game reads such a table (`CH:578`).
fn filled(file: &ItemFile, from: Shape, to: Shape) -> Vec<String> {
    let had: Vec<usize> = from.places().collect();
    let mut places: Vec<usize> = to.places().filter(|at| !had.contains(at)).collect();
    places.sort_unstable();
    if places.is_empty() || file.groups.iter().all(Vec::is_empty) {
        return Vec::new();
    }
    let columns = ep8_tables::item_fields();
    let mut names: Vec<String> = Vec::new();
    for &at in &places {
        let name = named(at, &columns);
        let name = name.split(" (").next().unwrap_or_default().to_owned();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    vec![format!(
        "bytes {} ({}): 0 in every item, as the game reads them for a table that has none; {} has no place for them",
        ranges(&places),
        names.join(", "),
        from.words()
    )]
}

/// What becomes of each field of an item's record from `from` to `to` (`columns`: into Episode 8's column files), in
/// `file`'s items; `lost`: the change's list, whose counts these are.
fn fields(file: &ItemFile, from: Shape, to: Shape, columns: bool, lost: &[Lost]) -> Vec<Fared> {
    let places = |shape: Shape| shape.places().map(Some).collect::<Vec<_>>();
    let forms = Forms {
        from: &places(from),
        to: &places(to),
        columns,
    };
    let game = ep8_tables::item_fields();
    let rows = file.groups.iter().map(Vec::len).sum();
    fared(
        &forms,
        EP64_RECORD,
        |at| named(at, &game),
        (rows, "item"),
        lost,
    )
}

/// Refuses `written` when the studio, opening it and `source` as tables, finds another value anywhere but `lost`'s
/// fields of `lost`'s items (as `file::nothing_lost` compares).
fn promised_tables(source: &[u8], written: &[u8], lost: &[Lost]) -> Result<()> {
    let (layouts, page) = (legacy_layout::store()?, CodePage::default());
    let open = |bytes: &[u8]| -> Result<TableDocument> {
        let (table, _) = file::open("Item.SData", bytes, LAYOUT, &layouts, page)?;
        TableDocument::decode(&table, &layouts)
    };
    let (a, b) = (open(source)?, open(written)?);
    let mut differences = Vec::new();
    file::differences(&a.schema, &a.root, &b.root, "", &mut differences)?;
    let mut allowed = std::collections::HashSet::new();
    for l in lost {
        for row in &l.rows {
            allowed.insert(format!("item {row} {}", l.what));
            allowed.insert(format!("item {row} fixed_record"));
        }
    }
    promised("Item.SData", &differences, |d| allowed.contains(d))
}

/// The files `target` is written over ([`episode_db::base_names`] for Episode 8's BinarySData).
pub(super) fn base_of(target: &str) -> Vec<String> {
    match target {
        DB => episode_db::base_names(),
        _ => Vec::new(),
    }
}

/// The form of the item table `source`: Episode 8's BinarySData, or the targets whose records are the length its own are.
pub(super) fn form(source: &[(String, Vec<u8>)]) -> Option<Form> {
    if episode_db::is_db(source) {
        return Some(Form {
            row: None,
            levels: None,
            targets: vec![DB],
        });
    }
    let [(_, bytes)] = source else { return None };
    let (shape, _) = shaped(&plain(Kind::Item, bytes).ok()?).ok()?;
    let same = TARGETS
        .iter()
        .filter(|t| t.id != DB && Shape::of(t) == shape);
    Some(Form {
        row: Some(shape.record()),
        levels: None,
        targets: same.map(|t| t.id).collect(),
    })
}

/// The bytes a row of `target`'s Item.SData has.
pub(super) fn row_of(target: &str) -> Option<usize> {
    let found = TARGETS.iter().find(|t| t.id == target && t.id != DB);
    found.map(|t| Shape::of(t).record())
}

/// The item table `source` (one file, Item.SData, or Episode 8's DBItemData with its text file) in `target`'s form, in
/// the envelope when `sealed`; Episode 8's BinarySData is written over `base` ([`episode_db`]).
pub(super) fn change(
    source: &[(String, Vec<u8>)],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    if episode_db::is_db(source) {
        if target.id == DB {
            return Err(FormatError::invalid(
                "the table is already Episode 8's BinarySData",
            ));
        }
        let (file, mut lost) = episode_db::from_db(source)?;
        let mut made = changed(&file.write(), target, sealed, base)?;
        lost.append(&mut made.lost);
        made.lost = lost;
        // The source's values were columns, whatever the record they were read into.
        as_columns(&mut made.fields);
        return Ok(made);
    }
    let [(_, bytes)] = source else {
        return Err(FormatError::invalid(
            "an item table is one file, Item.SData",
        ));
    };
    changed(bytes, target, sealed, base)
}

/// One Item.SData, `bytes`, in `target`'s form.
fn changed(
    bytes: &[u8],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    let body = plain(Kind::Item, bytes)?;
    let (from, file) = shaped(&body)?;
    let to = Shape::of(target);
    let rest = &body[file.write().len()..];
    if target.id == DB {
        let mut lost = lost(&file, from, to);
        let mut filled = filled(&file, from, to);
        let made = episode_db::to_db(&reshaped(&file, from, to), rest, base)?;
        lost.extend(made.lost);
        filled.extend(made.filled);
        return Ok(Change {
            outputs: made.outputs,
            fields: fields(&file, from, to, true, &lost),
            lost,
            filled,
            same: false,
        });
    }
    let made = reshaped(&file, from, to);
    let mut out = made.write();
    out.extend_from_slice(rest);
    let same = from == to;
    if same && out != body {
        return Err(FormatError::invalid(
            "Item.SData does not write back as it was read, so nothing was made",
        ));
    }
    let written = if sealed { envelope::seal(&out)? } else { out };
    // Read again in the target's form: its shape (unless it holds no item), its records, the bytes after them.
    let again = plain(Kind::Item, &written)?;
    let (back, read) = shaped(&again)?;
    let items = file.groups.iter().any(|g| !g.is_empty());
    if (items && back != to) || read.groups != made.groups || again[read.write().len()..] != *rest {
        return Err(FormatError::invalid(
            "Item.SData does not read back as written, so nothing was made",
        ));
    }
    let lost = lost(&file, from, to);
    promised_tables(bytes, &written, &lost)?;
    Ok(Change {
        outputs: vec![Output {
            name: target.file.to_owned(),
            bytes: written,
        }],
        filled: filled(&file, from, to),
        fields: fields(&file, from, to, false, &lost),
        lost,
        same,
    })
}
