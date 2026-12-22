//! `monsterEx.SData`, the old server's monsters as shStudio keeps them beside a client's monster list: shStudio's
//! "Import Server definitions" makes it, and its save writes it with the script `monster.sql`. No client reads it. A
//! count, then per monster its id, its name (a `u32` length with the NUL, the bytes), and 168 bytes: the client's model,
//! the 67 values of the server's `Mobs` after its name in that table's order, and a count of 9 drop places, each a
//! grade and a rate. shStudio2's newer form ends each record with Episode 8's monster colour: 173 bytes.
//! Never encrypted. The layout was read from the two real files and held against the script shStudio wrote from one
//! (`monster_ex/real_tests.rs`); the names are the server's columns in lower case, as `tables/server_file.rs` has them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::RangeInclusive;

use super::fields::{
    Slot, bytes_of, cut, fill, int, int_of, new_row, object_of, put_text, read_int, set, signed_of,
    store, stored_string, tables_of, take_text,
};
use super::item::sample;
use super::monster::{COLOUR, COLOUR_SLOTS, NEW_COLOUR};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::TableDocument;
use crate::tables::text::CodePage;

pub(crate) mod checks;
pub mod script;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod real_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

/// The bytes of a record after its name, without a colour.
pub const BODY: usize = 168;
/// The drop places of a monster: every record of both samples has 9, and `MobItems.ItemOrder` is 1 to 9.
pub const PLACES: usize = 9;
const PLACES_AT: usize = 110;

pub const LIST: &str = "monsters";

/// `Mobs` after `MobID` and `MobName`, in its own order: the column, where it is in a record's body, its bytes, and
/// whether a value with its highest bit set is negative in shStudio's script. In two bytes that is shStudio's mistake: it
/// puts a database's 55000 into the file as 55000 and writes -10536 ([`script::Form::ShStudio`]). See [`has_sign`].
pub const COLUMNS: [(&str, usize, usize, bool); 67] = [
    ("level", 4, 2, false),
    ("exp", 6, 2, true),
    ("ai", 8, 1, false),
    ("money1", 9, 2, true),
    ("money2", 11, 2, true),
    ("questitemid", 13, 2, false),
    ("hp", 15, 4, true),
    ("sp", 19, 2, true),
    ("mp", 21, 2, true),
    ("dex", 23, 2, false),
    ("wis", 25, 2, false),
    ("luc", 27, 2, false),
    ("day", 29, 1, false),
    ("size", 30, 1, false),
    ("attrib", 31, 1, false),
    ("defense", 32, 2, false),
    ("magic", 34, 2, false),
    ("resiststate1", 36, 1, false),
    ("resiststate2", 37, 1, false),
    ("resiststate3", 38, 1, false),
    ("resiststate4", 39, 1, false),
    ("resiststate5", 40, 1, false),
    ("resiststate6", 41, 1, false),
    ("resiststate7", 42, 1, false),
    ("resiststate8", 43, 1, false),
    ("resiststate9", 44, 1, false),
    ("resiststate10", 45, 1, false),
    ("resiststate11", 46, 1, false),
    ("resiststate12", 47, 1, false),
    ("resiststate13", 48, 1, false),
    ("resiststate14", 49, 1, false),
    ("resiststate15", 50, 1, false),
    ("resistskill1", 51, 1, false),
    ("resistskill2", 52, 1, false),
    ("resistskill3", 53, 1, false),
    ("resistskill4", 54, 1, false),
    ("resistskill5", 55, 1, false),
    ("resistskill6", 56, 1, false),
    ("normaltime", 57, 4, true),
    ("normalstep", 61, 1, false),
    ("chasetime", 62, 4, true),
    ("chasestep", 66, 1, false),
    ("chaserange", 67, 1, false),
    ("attacktype1", 68, 2, false),
    ("attacktime1", 70, 4, true),
    ("attackrange1", 74, 1, false),
    ("attack1", 75, 2, false),
    ("attackplus1", 77, 2, false),
    ("attackattrib1", 79, 1, false),
    ("attackspecial1", 80, 1, false),
    ("attackok1", 81, 1, false),
    ("attacktype2", 82, 2, false),
    ("attacktime2", 84, 4, true),
    ("attackrange2", 88, 1, false),
    ("attack2", 89, 2, false),
    ("attackplus2", 91, 2, false),
    ("attackattrib2", 93, 1, false),
    ("attackspecial2", 94, 1, false),
    ("attackok2", 95, 1, false),
    ("attacktype3", 96, 2, false),
    ("attacktime3", 98, 4, true),
    ("attackrange3", 102, 1, false),
    ("attack3", 103, 2, true),
    ("attackplus3", 105, 2, false),
    ("attackattrib3", 107, 1, false),
    ("attackspecial3", 108, 1, false),
    ("attackok3", 109, 1, false),
];

/// Whether a column of [`COLUMNS`] holds numbers below 0: only the signed ones of four bytes.
fn has_sign(width: usize, signed: bool) -> bool {
    signed && width == 4
}

/// The first four bytes: the client's model number in the low word. The high word is 0 in nearly every record of one
/// sample and leftover memory in 660 of the other's, so it is kept as it is and shown as a column of its own.
const HEAD: [(&str, Slot); 2] = [("image", int(0, 2)), ("unused", int(2, 2))];

/// The values the client's monster table holds too: this table's column and the client's. Each is the same in every
/// monster of both pairs of samples (`real_tests.rs`), the model number among them. The server's numbers the client
/// carries a copy of are in `COPIES`; the two other attack bytes are not told apart, so they are left out.
pub const CLIENT: [(&str, &str); 12] = [
    ("mobname", "display_name"),
    ("image", "model"),
    ("level", "level"),
    ("day", "source_size"),
    ("size", "movement_speed"),
    ("attrib", "element"),
    ("normaltime", "walk_milliseconds"),
    ("normalstep", "walk_distance"),
    ("chasetime", "run_milliseconds"),
    ("chasestep", "run_distance"),
    ("attackok1", "attack_kinds"),
    ("attackok3", "third_attack_kinds"),
];

/// A monster of the client's table, as its game numbers it: by its row.
pub struct ClientRow {
    pub name: String,
    /// The values of [`CLIENT`] after the name, then the colour's.
    pub values: Vec<i64>,
    /// The values of [`TOLD_BY`]; the studio's own layout has the level only.
    pub told: [Option<i64>; 4],
}

/// What [`ClientRow::values`] are: this table's column and the client's.
pub fn client_columns() -> impl Iterator<Item = (&'static str, &'static str)> {
    let colours = COLOUR_SLOTS.iter().map(|(name, _)| (*name, *name));
    CLIENT.into_iter().skip(1).chain(colours)
}

/// The server's numbers an old client's list carries beside [`CLIENT`] (`monster::SERVER_SLOTS`): this table's column, the
/// client's, and whether that is only the low byte of this one's two.
pub(crate) const COPIES: [(&str, &str, bool); 7] = [
    ("hp", "hp", false),
    ("ai", "ai", false),
    ("questitemid", "questitem", false),
    ("attacktype1", "attacktype1", true),
    ("attacktype2", "attacktype2", true),
    ("attacktype3", "attacktype3", true),
    ("attackplus3", "attackplus3", true),
];

/// A number of a client's monster that the server has too: the server's column, the client's, and the client's value.
pub struct Copied {
    pub server: Cow<'static, str>,
    pub client: Cow<'static, str>,
    /// The client holds only the low byte.
    pub low: bool,
    pub value: i64,
}

/// What monster `row` of an old client's table `doc` has of the server's numbers; `None`: no such row.
pub fn copied(doc: &TableDocument, row: usize) -> Result<Option<Vec<Copied>>> {
    let rows = tables_of(&doc.schema, &doc.root, LIST)?;
    let Some(row) = rows.get(row) else {
        return Ok(None);
    };
    let shown = CLIENT.into_iter().skip(1).map(|(s, c)| (s, c, false));
    let whole = &doc.schema.columns;
    let copies = COPIES.map(|(s, c, low)| (s, c, low && whole.iter().all(|w| w != c)));
    let (all, own) = (shown.chain(copies), whole.iter().map(String::as_str));
    let all: Vec<(&str, &str, bool)> = all.collect();
    // Episode 8's own columns go by the server's names.
    let more = own.filter(|own| all.iter().all(|(_, client, _)| client != own));
    let more: Vec<_> = more.map(|own| (own, own, false)).collect();
    let all = all.into_iter().chain(more).map(|(server, client, low)| {
        Ok(Copied {
            server: server.to_owned().into(),
            client: client.to_owned().into(),
            low,
            value: signed_of(&doc.schema, row, client)?,
        })
    });
    all.collect::<Result<_>>().map(Some)
}

/// The value of the colour's column `name`.
pub fn colour_of(colour: &[u8; COLOUR], name: &str) -> Option<i64> {
    match COLOUR_SLOTS.iter().find(|(c, _)| *c == name)?.1 {
        Slot::Int { at, width } => Some(read_int(colour, at, width) as i64),
        Slot::List { .. } => None,
    }
}

/// A colour whose values `value` gives; one it does not is a monster's without a colour.
pub fn colour_from(value: impl Fn(&str) -> Option<i64>) -> [u8; COLOUR] {
    let mut out = NEW_COLOUR;
    for (name, slot) in COLOUR_SLOTS {
        if let (Slot::Int { at, width }, Some(v)) = (*slot, value(name)) {
            out[at..at + width].copy_from_slice(&v.to_le_bytes()[..width]);
        }
    }
    out
}

/// The names of the monsters of the table `doc`, as it shows them.
pub fn names(doc: &TableDocument) -> Result<Vec<String>> {
    tables_of(&doc.schema, &doc.root, LIST)?
        .iter()
        .map(|row| {
            let name = bytes_of(&doc.schema, row, "mobname")?;
            Ok(String::from_utf8_lossy(&name).into_owned())
        })
        .collect()
}

/// The monsters of the client's table `doc`, in row order.
pub fn client_rows(doc: &TableDocument) -> Result<Vec<ClientRow>> {
    let rows = tables_of(&doc.schema, &doc.root, LIST)?;
    rows.iter()
        .map(|row| {
            let name = bytes_of(&doc.schema, row, CLIENT[0].1)?;
            // The studio's own layout has no colour.
            let colour = |name: &str| COLOUR_SLOTS.iter().any(|(c, _)| *c == name);
            let values = client_columns()
                .map(|(_, theirs)| match int_of(&doc.schema, row, theirs) {
                    Ok(value) => Ok(value as i64),
                    Err(_) if colour(theirs) => Ok(0),
                    Err(e) => Err(e),
                })
                .collect::<Result<_>>()?;
            Ok(ClientRow {
                name: String::from_utf8_lossy(&name).into_owned(),
                values,
                told: TOLD_BY.map(|(_, c)| int_of(&doc.schema, row, c).ok().map(|v| v as i64)),
            })
        })
        .collect()
}

/// The columns that tell a monster beside its name: the server's and the client's.
pub const TOLD_BY: [(&str, &str); 4] = [
    ("level", "level"),
    ("hp", "hp"),
    ("ai", "ai"),
    ("questitemid", "questitem"),
];

/// A monster of the server's side, as a client's list is matched with it.
pub struct Known<'a> {
    pub id: u32,
    pub name: &'a [u8],
    /// Its values of [`TOLD_BY`], those it has.
    pub told: [Option<i64>; 4],
}

/// So many equal names, or monsters whose values fit better, prove a match; fewer may be chance.
const NAMES_PROVE: usize = 2;
const VALUES_PROVE: usize = 8;

/// The number of the first row of `rows`: 0 as the game counts, 1 in a list shStudio made without the empty monster 0;
/// `None` when nothing proves either, so a row may be its neighbour. An empty first row is monster 0, unless the names
/// and the values both say otherwise.
pub fn first_number(known: &[Known], rows: &[ClientRow]) -> Option<usize> {
    // The monsters that fit only, or better, with the first row numbered 0, and 1.
    let (mut names, mut values) = ([0; 2], [0; 2]);
    let vote = |votes: &mut [usize; 2], [zero, one]: [usize; 2]| {
        votes[0] += usize::from(zero > one);
        votes[1] += usize::from(one > zero);
    };
    for k in known {
        let at = [0, 1].map(|first| rows.get((k.id as usize).checked_sub(first)?));
        let named = |r: &ClientRow| !k.name.is_empty() && r.name.as_bytes() == k.name;
        vote(&mut names, at.map(|r| usize::from(r.is_some_and(named))));
        if let [Some(zero), Some(one)] = at {
            let fit = |r: &ClientRow| {
                let both = k.told.iter().zip(&r.told);
                both.filter(|(a, b)| a.is_some() && a == b).count()
            };
            vote(&mut values, [zero, one].map(fit));
        }
    }
    let proven = |votes: [usize; 2], least: usize| {
        (0..2).find(|&k| votes[k] >= least && votes[k] > 3 * votes[1 - k])
    };
    let empty = (rows.first())
        .is_some_and(|r| r.name.is_empty() && r.told[..2].iter().all(|v| v.unwrap_or(0) == 0));
    match (proven(names, NAMES_PROVE), proven(values, VALUES_PROVE)) {
        (Some(a), Some(b)) if a == b => Some(a),
        _ if empty => Some(0),
        (Some(_), Some(_)) => None,
        (names, values) => names.or(values),
    }
}

/// The name of a drop place's column, `grade` or `rate` with its place from 1.
fn place_name(what: &str, place: usize) -> String {
    format!("{what}{}", place + 1)
}

/// Every integer column of a record but its id: name, offset, bytes.
fn numbers() -> impl Iterator<Item = (String, usize, usize)> {
    let head = HEAD.into_iter().filter_map(|(name, slot)| match slot {
        Slot::Int { at, width } => Some((name.to_owned(), at, width)),
        Slot::List { .. } => None,
    });
    let mobs = COLUMNS
        .iter()
        .map(|&(name, at, width, _)| (name.to_owned(), at, width));
    let places = (0..PLACES).flat_map(|p| {
        let at = PLACES_AT + 4 + 6 * p;
        [
            (place_name("grade", p), at, 2),
            (place_name("rate", p), at + 2, 4),
        ]
    });
    head.chain(mobs).chain(places)
}

/// The columns of a record the server has too: those of `Mobs`, then the drop places.
pub fn server_columns() -> impl Iterator<Item = String> {
    let mobs = COLUMNS.iter().map(|c| c.0.to_owned());
    mobs.chain((0..PLACES).flat_map(|p| [place_name("grade", p), place_name("rate", p)]))
}

/// The numbers the column `name` holds and [`ExRecord::value`] reads back as they were; `None` for no column of a record.
pub fn range(name: &str) -> Option<RangeInclusive<i64>> {
    let (_, _, width) = numbers().find(|n| n.0 == name)?;
    let all = 1i64 << (8 * width);
    Some(
        match COLUMNS.iter().any(|c| c.0 == name && has_sign(c.2, c.3)) {
            true => -all / 2..=all / 2 - 1,
            false => 0..=all - 1,
        },
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExRecord {
    pub id: u32,
    /// The name as stored, its NUL included.
    pub name: Vec<u8>,
    pub body: [u8; BODY],
}

impl ExRecord {
    /// A monster with every value 0 and nine empty drop places; `name` without its NUL.
    pub fn new(id: u32, name: &[u8]) -> Self {
        let mut body = [0; BODY];
        body[PLACES_AT..PLACES_AT + 4].copy_from_slice(&(PLACES as u32).to_le_bytes());
        Self {
            id,
            name: [cut(name), &[0]].concat(),
            body,
        }
    }

    /// Puts `value` in the column `name`; `false`, and nothing is changed, when the column has no room for it.
    pub fn set(&mut self, name: &str, value: i64) -> bool {
        let Some((_, at, width)) = numbers().find(|n| n.0 == name) else {
            return false;
        };
        let bits = 8 * width as u32;
        if value < -(1 << (bits - 1)) || value >= 1 << bits {
            return false;
        }
        self.body[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
        true
    }

    /// What a client's list is matched by ([`first_number`]).
    pub fn known(&self) -> Known<'_> {
        Known {
            id: self.id,
            name: &self.name[..self.name.len().saturating_sub(1)],
            told: TOLD_BY.map(|(column, _)| self.value(column)),
        }
    }

    /// The value of the column `name`; `None` for no column of a record.
    pub fn value(&self, name: &str) -> Option<i64> {
        if let Some(&(_, at, width, signed)) = COLUMNS.iter().find(|c| c.0 == name) {
            let bits = read_int(&self.body, at, width);
            let unused = 64 - 8 * width as u32;
            return Some(match has_sign(width, signed) {
                true => ((bits << unused) as i64) >> unused,
                false => bits as i64,
            });
        }
        let (_, at, width) = numbers().find(|n| n.0 == name)?;
        Some(read_int(&self.body, at, width) as i64)
    }

    /// The grade and the rate of each drop place, in order.
    pub fn drops(&self) -> [(u16, u32); PLACES] {
        std::array::from_fn(|p| {
            let at = PLACES_AT + 4 + 6 * p;
            (
                read_int(&self.body, at, 2) as u16,
                read_int(&self.body, at + 2, 4) as u32,
            )
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonsterExFile {
    pub monsters: Vec<ExRecord>,
    /// Each monster's colour in the 173-byte form, `None` in the 168-byte one (also when it holds no monster).
    pub colours: Option<Vec<[u8; COLOUR]>>,
}

impl MonsterExFile {
    /// The file of the open table `doc`, in the 173-byte form. A name the same in `base` keeps its bytes there.
    pub fn of(
        doc: &TableDocument,
        base: Option<&Self>,
        page: CodePage,
        notes: &mut Vec<String>,
    ) -> Result<Self> {
        from_doc(&doc.schema, &doc.root, base, page, notes)
    }

    /// Reads a file to its last byte, in the form that ends there. Refused, with the place, when neither does.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        match Self::parse_as(bytes, true) {
            Ok(file) if !file.monsters.is_empty() => Ok(file),
            // An empty list says nothing of its form: the older one.
            wide => Self::parse_as(bytes, false).or_else(|narrow| match wide {
                Ok(file) => Ok(file),
                // The form that was read further is the one the file is in.
                Err(e) if reached(&e) > reached(&narrow) => Err(e.1),
                Err(_) => Err(narrow.1),
            }),
        }
    }

    fn parse_as(bytes: &[u8], wide: bool) -> std::result::Result<Self, (usize, FormatError)> {
        let record = BODY + if wide { COLOUR } else { 0 };
        let mut r = ByteReader::new(bytes, "monsterEx.SData");
        let count = r.u32().map_err(|e| (0, e))?;
        let wrong = |at: usize, why: String| {
            let why =
                format!("monsterEx.SData, record {at} of {count} ({record} bytes a record): {why}");
            (at, FormatError::invalid(why))
        };
        if u64::from(count) * (8 + 1 + record) as u64 > r.remaining() as u64 {
            return Err(wrong(
                0,
                "the file is too short for that many monsters".to_owned(),
            ));
        }
        let mut monsters = Vec::with_capacity(count as usize);
        let mut colours = Vec::new();
        for at in 0..count as usize {
            let read = |r: &mut ByteReader<'_>| -> Result<ExRecord> {
                Ok(ExRecord {
                    id: r.u32()?,
                    name: take_text(r)?,
                    body: r.array::<BODY>()?,
                })
            };
            let m = read(&mut r).map_err(|e| wrong(at, format!("it is cut short ({e})")))?;
            if m.name.last() != Some(&0) {
                return Err(wrong(
                    at,
                    "its name does not end with a zero byte".to_owned(),
                ));
            }
            let places = read_int(&m.body, PLACES_AT, 4);
            if places != PLACES as u64 {
                return Err(wrong(
                    at,
                    format!("it has {places} drop places, not {PLACES}"),
                ));
            }
            monsters.push(m);
            if wide {
                let colour = r.array::<COLOUR>();
                colours.push(colour.map_err(|e| wrong(at, format!("it is cut short ({e})")))?);
            }
        }
        if !r.is_at_end() {
            let more = format!("{} bytes follow the last record", r.remaining());
            return Err(wrong(count as usize, more));
        }
        Ok(Self {
            monsters,
            colours: wide.then_some(colours),
        })
    }

    /// Whether `bytes` are this file, by what they hold: at least one monster, and every record to the last byte.
    pub fn is(bytes: &[u8]) -> bool {
        Self::parse(bytes).is_ok_and(|f| !f.monsters.is_empty())
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = (self.monsters.len() as u32).to_le_bytes().to_vec();
        for (i, m) in self.monsters.iter().enumerate() {
            out.extend_from_slice(&m.id.to_le_bytes());
            put_text(&mut out, &m.name);
            out.extend_from_slice(&m.body);
            if let Some(colours) = &self.colours {
                out.extend_from_slice(colours.get(i).unwrap_or(&NEW_COLOUR));
            }
        }
        out
    }

    /// The same monsters with a colour (the one the game draws a monster without one with) or without.
    pub(super) fn with_colour(&self, wide: bool) -> Self {
        let drawn = || vec![NEW_COLOUR; self.monsters.len()];
        Self {
            monsters: self.monsters.clone(),
            colours: wide.then(|| self.colours.clone().unwrap_or_else(drawn)),
        }
    }
}

fn reached((at, _): &(usize, FormatError)) -> usize {
    *at
}

/// Whether the file name `name` is one shStudio gives this file: a monster list's name with `Ex` behind it, which
/// `MonsterIndex` is not.
pub fn is_named(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.strip_suffix(".sdata").unwrap_or(&name);
    let word = stem.split(|c: char| !c.is_ascii_alphanumeric()).next();
    let word = word.unwrap_or_default();
    (stem.ends_with("ex") && !stem.ends_with("index") && word.contains("monster"))
        || matches!(word, "monsterex" | "monsterdataex" | "dbmonsterdataex")
}

/// The table of `file` (the studio's own): a row per record in file order, its name cut at its NUL and read in `page`.
pub(crate) fn to_doc(file: &MonsterExFile, schema: &Schema, page: CodePage) -> Result<Table> {
    let object = object_of(schema, "MonsterEx")?;
    let columns: Vec<(String, usize, usize)> = numbers().collect();
    let slots: Vec<(&str, Slot)> = columns
        .iter()
        .map(|(n, at, w)| (&**n, int(*at, *w)))
        .collect();
    let mut rows = Vec::with_capacity(file.monsters.len());
    for (i, m) in file.monsters.iter().enumerate() {
        let mut row = new_row(schema, object)?;
        fill(
            schema,
            &mut row,
            &m.id.to_le_bytes(),
            &[("mobid", int(0, 4))],
        )?;
        let name = page.decode_lossy(cut(&m.name)).into_bytes();
        set(schema, &mut row, "mobname", Value::String(name))?;
        fill(schema, &mut row, &m.body, &slots)?;
        if let Some(c) = file.colours.as_ref().and_then(|c| c.get(i)) {
            fill(schema, &mut row, c, COLOUR_SLOTS)?;
        }
        rows.push(row);
    }
    let mut root = new_row(schema, object_of(schema, "MonsterExTable")?)?;
    set(schema, &mut root, LIST, Value::Vector(Vector::Tables(rows)))?;
    Ok(root)
}

/// monsterEx.SData for the table `root`, in `base`'s form (without one, the 173-byte one shStudio2 writes). A name
/// `base` reads the same for the same id keeps its stored bytes; every other byte is a column's.
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&MonsterExFile>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<MonsterExFile> {
    let mut names: HashMap<u32, &[u8]> = HashMap::new();
    for m in base.iter().flat_map(|b| &b.monsters) {
        names.entry(m.id).or_insert(&m.name);
    }
    let columns: Vec<(String, usize, usize)> = numbers().collect();
    let slots: Vec<(&str, Slot)> = columns
        .iter()
        .map(|(n, at, w)| (&**n, int(*at, *w)))
        .collect();
    let mut lossy = Vec::new();
    let (mut monsters, mut colours) = (Vec::new(), Vec::new());
    for row in tables_of(schema, root, LIST)? {
        let id = int_of(schema, row, "mobid")? as u32;
        let was = names.get(&id).copied();
        let text = bytes_of(schema, row, "mobname")?;
        let mut name = stored_string(page, &text, was, || id.to_string(), &mut lossy);
        // An empty name is stored as its NUL alone.
        if name.is_empty() {
            name.push(0);
        }
        let mut body = [0; BODY];
        store(schema, row, &mut body, &slots)?;
        body[PLACES_AT..PLACES_AT + 4].copy_from_slice(&(PLACES as u32).to_le_bytes());
        let mut colour = NEW_COLOUR;
        store(schema, row, &mut colour, COLOUR_SLOTS)?;
        monsters.push(ExRecord { id, name, body });
        colours.push(colour);
    }
    if !lossy.is_empty() {
        notes.push(format!(
            "monsters {}: a letter of the name has no form in the code page and was written as ?",
            sample(&lossy)
        ));
    }
    Ok(MonsterExFile {
        monsters,
        colours: base.is_none_or(|b| b.colours.is_some()).then_some(colours),
    })
}
