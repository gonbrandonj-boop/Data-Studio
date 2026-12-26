//! Episode 8's `DB*.SData` tables: a data table of named columns with one 8-byte cell per column and
//! row, and a text table beside it. A row is read and written through the legacy record it stands for,
//! so only the cells whose legacy bytes changed are touched, and every other column stays as it was.

use std::collections::{HashMap, HashSet, VecDeque};

use super::envelope::{self, HEADER};
use super::fields::{cut, put_text, read_int, take_text, write_int};
use super::item::sample;
use super::{Output, envelope::crc32};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};

mod columns;

/// What opens every table and is never looked at.
const TABLE_HEADER: usize = 0x80;
/// A table that claims more columns is refused (the real ones have under 200).
const MAX_COLUMNS: u32 = 4096;
/// A table that claims more rows is refused (the largest real one has under 70,000).
const MAX_ROWS: usize = 1_000_000;
/// The one column that holds text in a data table: a length byte, then the bytes.
pub(super) const CODE: &str = "ProductCode";
/// A product's price and the one the mall shows instead when its price list is the second. The table
/// document keeps the first.
const PRICES: [&str; 2] = ["Multi_BuyCost1", "Multi_BuyCost2"];
/// Where the padded length of an encrypted body is. The CRC32 of the body without its padding is
/// the dword before it, which no client reads but every file of the live set has.
const LENGTH: usize = envelope::DB_LENGTH;

/// A file of Episode 8's data: one in an envelope is held with its body decrypted.
#[derive(Debug, Clone)]
pub(super) struct Held {
    /// The path under the client's `data` folder, with `/`.
    pub path: String,
    pub header: Option<[u8; HEADER]>,
    pub body: Vec<u8>,
}

impl Held {
    /// A file of the disk, its body decrypted.
    pub fn read(name: String, bytes: &[u8]) -> Self {
        let header = bytes
            .first_chunk::<HEADER>()
            .filter(|h| envelope::is_enveloped(*h));
        let mut body = bytes[header.map_or(0, |h| h.len())..].to_vec();
        if header.is_some() {
            envelope::decrypt(&mut body);
        }
        Self {
            path: name,
            header: header.copied(),
            body,
        }
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or_default()
    }

    /// The body of a file in the legacy format, whose header gives its size.
    pub fn legacy(&self) -> &[u8] {
        let size = self.header.map_or(self.body.len(), |h| {
            u32::from_le_bytes([h[44], h[45], h[46], h[47]]) as usize
        });
        &self.body[..size.min(self.body.len())]
    }

    /// The file as the client has it.
    pub fn original(&self) -> Output {
        let mut bytes = self.header.map_or_else(Vec::new, |h| h.to_vec());
        let at = bytes.len();
        bytes.extend_from_slice(&self.body);
        if self.header.is_some() {
            envelope::encrypt(&mut bytes[at..]);
        }
        self.output(bytes)
    }

    /// The file with another body in the legacy format.
    pub fn with_legacy(&self, body: &[u8]) -> Result<Output> {
        if body == self.legacy() {
            return Ok(self.original());
        }
        Ok(self.output(if self.header.is_some() {
            envelope::seal(body)?
        } else {
            body.to_vec()
        }))
    }

    /// The file with another table.
    pub fn with_table(&self, mut body: Vec<u8>) -> Result<Output> {
        let Some(mut header) = self.header else {
            return Ok(self.output(body));
        };
        header[LENGTH - 4..LENGTH].copy_from_slice(&crc32(&body).to_le_bytes());
        body.resize(body.len().next_multiple_of(16), 0);
        let length = u32::try_from(body.len())
            .map_err(|_| FormatError::invalid("the table is larger than 4 GiB"))?;
        header[LENGTH..LENGTH + 4].copy_from_slice(&length.to_le_bytes());
        envelope::encrypt(&mut body);
        Ok(self.output([header.as_slice(), &body].concat()))
    }

    fn output(&self, bytes: Vec<u8>) -> Output {
        Output {
            name: self.path.clone(),
            bytes,
        }
    }
}

/// The column names and the record count; what comes before the count is kept as stored.
fn header(r: &mut ByteReader<'_>) -> Result<Vec<String>> {
    r.take(TABLE_HEADER)?;
    let width = r.u32()?;
    if width == 0 || width > MAX_COLUMNS {
        return Err(FormatError::invalid(format!("{width} columns")));
    }
    (0..width)
        .map(|_| {
            let units = usize::from(r.u8()?);
            let name = r.take(units * 2)?.as_chunks::<2>().0;
            let name: Vec<u16> = name.iter().map(|u| u16::from_le_bytes(*u)).collect();
            Ok(String::from_utf16_lossy(&name))
        })
        .collect()
}

/// A signed count: below one there is no row.
fn rows(r: &mut ByteReader<'_>) -> Result<usize> {
    let count = usize::try_from(r.u32()? as i32).unwrap_or(0);
    if count > MAX_ROWS {
        return Err(FormatError::invalid(format!("{count} rows")));
    }
    Ok(count)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    /// One per column; 0 at [`CODE`]'s.
    pub cells: Vec<i64>,
    code: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(super) struct Data {
    /// Everything before the record count, as stored.
    head: Vec<u8>,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    /// What follows the last row (an encrypted file's padding).
    rest: Vec<u8>,
}

impl Data {
    pub fn parse(body: &[u8]) -> Result<Self> {
        let mut r = ByteReader::new(body, "an Episode 8 table");
        let columns = header(&mut r)?;
        let head = body[..r.position()].to_vec();
        let count = rows(&mut r)?;
        let mut rows = Vec::new();
        for _ in 0..count {
            let mut row = Row {
                cells: Vec::with_capacity(columns.len()),
                code: Vec::new(),
            };
            for column in &columns {
                if column == CODE {
                    let length = usize::from(r.u8()?);
                    row.code = r.take(length)?.to_vec();
                    row.cells.push(0);
                } else {
                    row.cells.push(r.u64()? as i64);
                }
            }
            rows.push(row);
        }
        let rest = r.take(r.remaining())?.to_vec();
        Ok(Self {
            head,
            columns,
            rows,
            rest,
        })
    }

    /// This table with `cells` as its rows, one number for each column: of a table without a [`CODE`] column.
    pub fn with_cells(&self, cells: Vec<Vec<i64>>) -> Self {
        let row = |cells| Row {
            cells,
            code: Vec::new(),
        };
        Self {
            rows: cells.into_iter().map(row).collect(),
            ..self.clone()
        }
    }

    /// Whether nothing but padding follows the last row: zeros, fewer than a cipher block of them.
    pub fn ends_at_its_rows(&self) -> bool {
        self.rest.len() < 16 && self.rest.iter().all(|b| *b == 0)
    }

    /// `file`, which held this table, with `new` instead: byte for byte when no row differs, else written and read
    /// back first.
    pub fn rewritten(&self, file: &Held, new: &Self) -> Result<Output> {
        if new.rows == self.rows {
            return Ok(file.original());
        }
        let body = new.write(file.header.is_none())?;
        if Self::parse(&body)?.rows != new.rows {
            return Err(FormatError::invalid(
                "the table does not read back as written",
            ));
        }
        file.with_table(body)
    }

    fn write(&self, rest: bool) -> Result<Vec<u8>> {
        let mut out = self.head.clone();
        out.extend_from_slice(&(self.rows.len() as u32).to_le_bytes());
        for row in &self.rows {
            for (column, cell) in self.columns.iter().zip(&row.cells) {
                if column == CODE {
                    let length = u8::try_from(row.code.len())
                        .map_err(|_| FormatError::invalid("a code is longer than 255 bytes"))?;
                    out.push(length);
                    out.extend_from_slice(&row.code);
                } else {
                    out.extend_from_slice(&cell.to_le_bytes());
                }
            }
        }
        if rest {
            out.extend_from_slice(&self.rest);
        }
        Ok(out)
    }
}

pub(crate) type Key = Vec<i64>;
pub(crate) type Text = Vec<u8>;

#[derive(Debug, Clone)]
pub(super) struct Texts {
    pub head: Vec<u8>,
    /// The columns that are no keys, in file order.
    pub columns: Vec<String>,
    pub rows: Vec<(Key, Vec<Text>)>,
    pub rest: Vec<u8>,
}

impl Texts {
    /// `DecodeTextTable`: a row starts with its keys, whatever the header's order. The item mall's header does not name
    /// its one key.
    pub fn parse(body: &[u8], keys: &[&str]) -> Result<Self> {
        let mut r = ByteReader::new(body, "an Episode 8 text table");
        let mut columns = header(&mut r)?;
        columns.retain(|c| !keys.contains(&c.as_str()));
        let head = body[..r.position()].to_vec();
        let rows = (0..rows(&mut r)?)
            .map(|_| {
                let key = keys.iter().map(|_| Ok(r.u64()? as i64));
                let key = key.collect::<Result<_>>()?;
                let texts = columns.iter().map(|_| take_text(&mut r));
                Ok((key, texts.collect::<Result<_>>()?))
            })
            .collect::<Result<_>>()?;
        let rest = r.take(r.remaining())?.to_vec();
        Ok(Self {
            head,
            columns,
            rows,
            rest,
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = self.head.clone();
        out.extend_from_slice(&(self.rows.len() as u32).to_le_bytes());
        for (key, texts) in &self.rows {
            out.extend(key.iter().flat_map(|k| k.to_le_bytes()));
            for text in texts {
                put_text(&mut out, text);
            }
        }
        out.extend_from_slice(&self.rest);
        out
    }
}

/// The codes of `all` that are there once and not empty, with their places.
pub(super) fn once<'c>(all: &[&'c [u8]]) -> HashMap<&'c [u8], usize> {
    let mut places: HashMap<&[u8], Option<usize>> = HashMap::new();
    for (i, code) in all.iter().enumerate().filter(|(_, code)| !code.is_empty()) {
        places
            .entry(code)
            .and_modify(|p| *p = None)
            .or_insert(Some(i));
    }
    places
        .into_iter()
        .filter_map(|(code, at)| Some((code, at?)))
        .collect()
}

/// The rows of a text file: each key once, with the texts of `spec` ([`CODE`] is none) in its order. Of a key listed twice the
/// last row counts, as in [`Db::records`]. Refused when a column is missing (the item mall's file never names its key).
pub(super) fn texts_of(file: &Held, spec: &Spec) -> Result<Vec<(Key, Vec<Text>)>> {
    let named = header(&mut ByteReader::new(&file.body, "an Episode 8 text table"))?;
    let keys = spec.keys.iter().filter(|k| **k != "goods_id");
    let texts = || spec.texts.iter().map(String::as_str).filter(|t| *t != CODE);
    let mut needed = keys.copied().chain(texts());
    if let Some(missing) = needed.find(|n| named.iter().all(|c| c != n)) {
        return Err(FormatError::invalid(format!("it has no column {missing}")));
    }
    let table = Texts::parse(&file.body, spec.keys)?;
    let columns: Vec<usize> = texts()
        .filter_map(|name| table.columns.iter().position(|c| c == name))
        .collect();
    let last: HashMap<&Key, usize> = table.rows.iter().map(|r| &r.0).zip(0..).collect();
    let rows = table.rows.iter().zip(0..).filter(|(r, i)| last[&r.0] == *i);
    let row = |((key, texts), _): (&(Key, Vec<Text>), usize)| {
        let texts = columns.iter().map(|&c| texts[c].clone()).collect();
        (key.clone(), texts)
    };
    Ok(rows.map(row).collect())
}

/// The keys of a text file listed more than once whose earlier rows hold other texts of `spec` than the last one, which
/// [`texts_of`] keeps: what a table made of the file does not hold.
pub(super) fn texts_twice(file: &Held, spec: &Spec) -> Result<Vec<Key>> {
    let table = Texts::parse(&file.body, spec.keys)?;
    let columns: Vec<usize> = (spec.texts.iter())
        .filter_map(|name| table.columns.iter().position(|c| c == name))
        .collect();
    let rows = &table.rows;
    let last: HashMap<&Key, usize> = rows.iter().map(|r| &r.0).zip(0..).collect();
    let texts = |i: usize| columns.iter().map(move |&c| &rows[i].1[c]);
    let mut twice: Vec<Key> = Vec::new();
    for (i, (key, _)) in rows.iter().enumerate() {
        let other = last[key] != i && !texts(i).eq(texts(last[key]));
        if other && !twice.contains(key) {
            twice.push(key.clone());
        }
    }
    Ok(twice)
}

/// A legacy record: its key, its fixed bytes, and its texts without their last NUL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub key: Key,
    pub fixed: Vec<u8>,
    pub texts: Vec<Text>,
}

impl Record {
    pub fn is_empty(&self) -> bool {
        self.fixed.iter().all(|&b| b == 0) && self.texts.iter().all(Vec::is_empty)
    }
}

/// A stored legacy text as Episode 8 stores it.
pub(super) fn without_nul(stored: &[u8]) -> Text {
    stored.strip_suffix(&[0]).unwrap_or(stored).to_vec()
}

/// The legacy form of an Episode 8 text.
pub(super) fn with_nul(text: &[u8]) -> Vec<u8> {
    [text, &[0]].concat()
}

/// How a table's rows stand for legacy records.
pub(super) struct Spec {
    pub data: &'static str,
    /// The text table's name without its language, or nothing.
    pub text: &'static str,
    pub keys: &'static [&'static str],
    /// Column, offset and width in the fixed bytes. The first of a column named twice is the one written.
    pub fields: Vec<(String, usize, usize)>,
    /// Those of `fields` no table document keeps: a row made new has 0 there.
    pub unkept: &'static [&'static str],
    /// The columns of a record's texts, in its order.
    pub texts: Vec<String>,
    /// For a table whose records are found by their key: which keys it holds. Other rows are left alone. `None`: every row
    /// is a record, found by its place.
    pub keyed: Option<fn(&[i64]) -> bool>,
}

/// The columns a list of the file has as fields of its own (`ep8_columns.rs`), and each row's values of them by its key's
/// first number.
#[derive(Debug, Clone, Default)]
pub(super) struct More {
    pub columns: Vec<usize>,
    pub of: HashMap<i64, Vec<i64>>,
}

impl Spec {
    /// Which of a file's `columns` a record holds whole: its keys and fields, but for those named in `cut`.
    pub fn held_whole(&self, columns: &[String], cut: &[&str]) -> Vec<usize> {
        let fields = self.fields.iter().map(|f| f.0.as_str());
        let fields = fields.filter(|f| !cut.contains(f));
        let names = self.keys.iter().copied().chain(fields);
        names.filter_map(|name| column_of(columns, name)).collect()
    }

    /// The size of a record's fixed bytes.
    pub fn size(&self) -> usize {
        let ends = self.fields.iter().map(|f| f.1 + f.2);
        ends.max().unwrap_or(0)
    }
}

/// A data table with its texts.
pub(super) struct Db<'a> {
    spec: Spec,
    file: &'a Held,
    data: Data,
    text: Option<(&'a Held, Texts)>,
    /// What a save writes beside the records.
    pub more: More,
}

/// A name some sets use for a column.
fn other_name(column: &str) -> &str {
    match column {
        "questitem" => "questitem1",
        "Multi_BuyCost1" => "BuyCost",
        _ => column,
    }
}

/// Where the column `name` is, under its own name or its other one.
fn column_of(columns: &[String], name: &str) -> Option<usize> {
    let at = |name: &str| columns.iter().position(|c| c == name);
    at(name).or_else(|| at(other_name(name)))
}

impl<'a> Db<'a> {
    /// The table `spec` names in `files`; its texts may be missing (`Source::Text`).
    pub fn open(spec: Spec, files: &'a [Held]) -> Result<Self> {
        let named = |e: FormatError, file: &Held| {
            FormatError::invalid(format!("{} cannot be read: {e}", file.name()))
        };
        let data_name = format!("{}.SData", spec.data);
        let file = files
            .iter()
            .find(|f| f.name() == data_name)
            .ok_or_else(|| FormatError::invalid(format!("its source has no {data_name}")))?;
        let data = Data::parse(&file.body).map_err(|e| named(e, file))?;
        let is_text = |f: &&Held| {
            !spec.text.is_empty()
                && f.name()
                    .strip_prefix(spec.text)
                    .is_some_and(|rest| rest == ".SData" || rest.starts_with('_'))
        };
        let text = files
            .iter()
            .find(is_text)
            .map(|f| {
                Ok((
                    f,
                    Texts::parse(&f.body, spec.keys).map_err(|e| named(e, f))?,
                ))
            })
            .transpose()?;
        Ok(Self {
            spec,
            file,
            data,
            text,
            more: More::default(),
        })
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    fn column(&self, name: &str) -> Option<usize> {
        column_of(&self.data.columns, name)
    }

    fn key_columns(&self) -> Result<Vec<usize>> {
        let of = |&key: &&str| {
            self.column(key)
                .ok_or_else(|| FormatError::invalid(format!("{} has no {key}", self.file.name())))
        };
        self.spec.keys.iter().map(of).collect()
    }

    /// The record of every row, in the file's order. A column or text the set lacks reads as 0 or nothing; of a text
    /// listed twice the last counts.
    pub fn records(&self) -> Result<Vec<Record>> {
        let keys = self.key_columns()?;
        let fields: Vec<_> = self
            .spec
            .fields
            .iter()
            .map(|(name, at, width)| (self.column(name), *at, *width))
            .collect();
        let size = self.spec.size();
        let texts: HashMap<&[i64], &Vec<Text>> = self
            .text
            .iter()
            .flat_map(|(_, t)| &t.rows)
            .map(|(key, texts)| (key.as_slice(), texts))
            .collect();
        let text_column = |name: &String| {
            let (_, t) = self.text.as_ref()?;
            t.columns.iter().position(|c| c == name)
        };
        let text_columns: Vec<_> = self.spec.texts.iter().map(text_column).collect();
        Ok(self
            .data
            .rows
            .iter()
            .map(|row| {
                let key: Key = keys.iter().map(|&k| row.cells[k]).collect();
                let mut fixed = vec![0; size];
                for &(column, at, width) in &fields {
                    let value = column.map_or(0, |c| row.cells[c]);
                    write_int(&mut fixed, at, width, value as u64);
                }
                let own = texts.get(key.as_slice());
                let text = |(name, column): (&String, &Option<usize>)| {
                    if name == CODE {
                        return row.code.clone();
                    }
                    let text = own.zip(*column).and_then(|(own, c)| own.get(c));
                    text.cloned().unwrap_or_default()
                };
                let texts = self.spec.texts.iter().zip(&text_columns).map(text);
                Record {
                    texts: texts.collect(),
                    key,
                    fixed,
                }
            })
            .collect())
    }

    /// The rows that are records of the table.
    pub fn held(&self) -> Result<Vec<Record>> {
        let mut records = self.records()?;
        records.retain(|r| self.holds(&r.key));
        Ok(records)
    }

    /// The record the file has for each of the rows with the keys `new` (and [`CODE`]s `codes`, none for a table without
    /// them), an empty one for a new row.
    pub fn lined_up(&self, new: &[Key], codes: &[Text]) -> Result<Vec<Record>> {
        let old = self.records()?;
        let keys: Vec<&[i64]> = new.iter().map(Vec::as_slice).collect();
        let empty = Record {
            key: Vec::new(),
            fixed: vec![0; self.spec.size()],
            texts: vec![Vec::new(); self.spec.texts.len()],
        };
        let of = |place: Option<usize>| old[..].get(place?);
        let codes: Vec<&[u8]> = codes.iter().map(Vec::as_slice).collect();
        let places = self.places(&old, &keys, &codes, |_, _| false).into_iter();
        Ok(places.map(|p| of(p).unwrap_or(&empty).clone()).collect())
    }

    /// The files as they were.
    pub fn originals(&self) -> Vec<Output> {
        let text = self.text.iter().map(|(file, _)| file.original());
        std::iter::once(self.file.original()).chain(text).collect()
    }

    /// The files with `new` as the table's records. A file nothing changed in comes back byte for byte. What no column
    /// holds is left out and noted.
    pub fn write(&self, new: &[Record], notes: &mut Vec<String>) -> Result<Vec<Output>> {
        self.one_text_each(new)?;
        let old = self.records()?;
        self.whole_ids(&old)?;
        let keys: Vec<&[i64]> = new.iter().map(|r| r.key.as_slice()).collect();
        let code = self.spec.texts.iter().position(|t| t == CODE);
        let codes = code.map_or_else(Vec::new, |c| new.iter().map(|r| &r.texts[c][..]).collect());
        let places = self.places(&old, &keys, &codes, |n, i| new[n] == old[i]);
        // An id the legacy table has to fill up to is no row here.
        let gap = |(r, p): &(&Record, &Option<usize>)| {
            let more = self.more.of.get(&r.key[0]);
            let more = more.is_some_and(|m| m.iter().any(|&v| v != 0));
            self.spec.keyed.is_some() && p.is_none() && r.is_empty() && !more
        };
        let (new, places): (Vec<&Record>, Vec<Option<usize>>) = new
            .iter()
            .zip(&places)
            .filter(|pair| !gap(pair))
            .map(|(r, p)| (r, *p))
            .unzip();
        let data = Data {
            rows: self.data_rows(&old, &new, &places, notes)?,
            ..self.data.clone()
        };
        let text = self.text.as_ref().map(|(file, texts)| {
            let rows = self.text_rows(texts, &old, &new, &places);
            (
                *file,
                Texts {
                    rows,
                    ..texts.clone()
                },
            )
        });
        self.read_back(&data, &text, &new, notes)?;

        let mut out = Vec::new();
        out.push(if data.rows == self.data.rows {
            self.file.original()
        } else {
            let body = data.write(self.file.header.is_none())?;
            if Data::parse(&body)?.rows != data.rows {
                return Err(FormatError::invalid(
                    "the table does not read back as written",
                ));
            }
            self.file.with_table(body)?
        });
        if let (Some((file, texts)), Some((_, was))) = (&text, &self.text) {
            out.push(if texts.rows == was.rows {
                file.original()
            } else {
                let body = texts.write();
                if Texts::parse(&body, self.spec.keys)?.rows != texts.rows {
                    return Err(FormatError::invalid(
                        "the texts do not read back as written",
                    ));
                }
                file.with_table(body)?
            });
        }
        Ok(out)
    }

    /// Refuses two rows of one id with different texts: the text table has one row for both.
    fn one_text_each(&self, new: &[Record]) -> Result<()> {
        let mut seen: HashMap<&[i64], &Record> = HashMap::new();
        for record in new.iter().filter(|_| self.text.is_some()) {
            let first = seen.entry(&record.key).or_insert(record);
            let mut texts = self
                .spec
                .texts
                .iter()
                .zip(first.texts.iter().zip(&record.texts));
            if texts.any(|(name, (a, b))| name != CODE && a != b) {
                // What the table document calls the item mall's `goods_id`.
                let id = match self.spec.keys[0] {
                    "goods_id" => "unknown08",
                    _ => "id",
                };
                return Err(FormatError::invalid(format!(
                    "two rows have the {id} {} and different texts, and Episode 8 keeps one text for each: give one of them another {id}",
                    record.key[0]
                )));
            }
        }
        Ok(())
    }

    /// Refuses a file with an id its legacy field cuts: the table document has another one, so its rows cannot be told.
    fn whole_ids(&self, old: &[Record]) -> Result<()> {
        let field = self
            .spec
            .fields
            .iter()
            .find(|f| f.0 == self.spec.keys[0] && self.spec.keyed.is_none());
        // An 8-byte field holds every id.
        let cut = |r: &&Record| {
            field.is_some_and(|f| r.key[0].checked_shr(8 * f.2 as u32).is_some_and(|v| v != 0))
        };
        old.iter().find(cut).map_or(Ok(()), |r| {
            Err(FormatError::invalid(format!(
                "{} has the id {}, which is too large for the table",
                self.file.name(),
                r.key[0]
            )))
        })
    }

    /// Whether a row of the file is a record of the table.
    fn holds(&self, key: &[i64]) -> bool {
        self.spec.keyed.is_none_or(|range| range(key))
    }

    /// The row each of the records with the keys `new` has in the file.
    fn places(
        &self,
        old: &[Record],
        new: &[&[i64]],
        codes: &[&[u8]],
        same: impl Fn(usize, usize) -> bool,
    ) -> Vec<Option<usize>> {
        let mut places = vec![None; new.len()];
        let code = self.spec.texts.iter().position(|t| t == CODE);
        // Codes as the game reads them: the file's own may be padded with NULs, which the table document does not have.
        let codes: Vec<&[u8]> = codes.iter().map(|code| cut(code)).collect();
        let alike = |n: usize, i: usize| code.is_none_or(|c| codes[n] == cut(&old[i].texts[c]));
        // A product is told by its code, when one alone has it: it may have taken the number a removed one had.
        if let Some(c) = code {
            let had: Vec<&[u8]> = old.iter().map(|r| cut(&r.texts[c])).collect();
            let had = once(&had);
            for (code, n) in once(&codes) {
                places[n] = had.get(code).copied();
            }
        }
        let found: HashSet<usize> = places.iter().flatten().copied().collect();
        let mut by_key: HashMap<&[i64], VecDeque<usize>> = HashMap::new();
        let left = old.iter().enumerate();
        for (i, record) in left.filter(|(i, r)| self.holds(&r.key) && !found.contains(i)) {
            let rows = by_key.entry(&record.key).or_default();
            if self.spec.keyed.is_some() {
                // The last row of a key counts, as a map keeps it.
                rows.clear();
            }
            rows.push_back(i);
        }
        // Rows that share an id keep their order. When one came or went: first those nobody edited, then those that did
        // not move.
        let mut more: HashMap<&[i64], isize> = HashMap::new();
        for (key, _) in new.iter().zip(&places).filter(|(_, p)| p.is_none()) {
            *more.entry(key).or_default() += 1;
        }
        for (key, rows) in &by_key {
            *more.entry(key).or_default() -= rows.len() as isize;
        }
        let tests: [&dyn Fn(usize, usize) -> bool; 2] = [&same, &|n, i| n == i];
        for test in tests {
            for (n, key) in new.iter().enumerate() {
                if places[n].is_none()
                    && more[key] != 0
                    && let Some(rows) = by_key.get_mut(*key)
                    && let Some(at) = rows.iter().position(|&i| test(n, i))
                {
                    places[n] = rows.remove(at);
                }
            }
        }
        for (place, key) in places.iter_mut().zip(new).filter(|(p, _)| p.is_none()) {
            *place = by_key.get_mut(*key).and_then(VecDeque::pop_front);
        }
        // A row whose id was edited keeps its place after the row before it, and with it the columns the table document
        // lacks; a product of another code is another product.
        if self.spec.keyed.is_none() {
            let used: HashSet<usize> = places.iter().flatten().copied().collect();
            let mut next = 0;
            for (n, place) in places.iter_mut().enumerate() {
                if place.is_none() && next < old.len() && !used.contains(&next) && alike(n, next) {
                    *place = Some(next);
                }
                next = place.map_or(next, |i| i + 1);
            }
        }
        places
    }

    fn data_rows(
        &self,
        old: &[Record],
        new: &[&Record],
        places: &[Option<usize>],
        notes: &mut Vec<String>,
    ) -> Result<Vec<Row>> {
        let keys = self.key_columns()?;
        let mut seen = HashSet::new();
        let fields: Vec<_> = self
            .spec
            .fields
            .iter()
            .filter_map(|(name, at, width)| Some((self.column(name)?, *at, *width)))
            .filter(|(column, ..)| seen.insert(*column))
            .collect();
        let code = self.spec.texts.iter().position(|t| t == CODE);
        let code = code.filter(|_| self.column(CODE).is_some());
        // A new product, and one that had neither price, gets its first price as the second too.
        let prices = PRICES.map(|name| self.column(name));
        let was_free = |place: &Option<usize>| {
            let was = place.map(|i| &self.data.rows[i].cells);
            was.is_some_and(|was| prices.iter().flatten().all(|&c| was[c] == 0))
        };
        let mut rows = Vec::with_capacity(new.len());
        for (record, place) in new.iter().zip(places) {
            let (mut row, was) = match place {
                Some(i) => (self.data.rows[*i].clone(), Some(&old[*i])),
                None => {
                    let cells = vec![0; self.data.columns.len()];
                    let code = Vec::new();
                    (Row { cells, code }, None)
                }
            };
            for &(column, at, width) in &fields {
                let value = read_int(&record.fixed, at, width);
                if was.is_none_or(|w| read_int(&w.fixed, at, width) != value) {
                    // A negative cell stays one when the new value is negative in its width.
                    let shift = 64 - 8 * width as u32;
                    row.cells[column] = if row.cells[column] < 0 {
                        ((value << shift) as i64) >> shift
                    } else {
                        value as i64
                    };
                }
            }
            if let [Some(first), Some(second)] = prices
                && was.is_none_or(|_| was_free(place))
            {
                row.cells[second] = row.cells[first];
            }
            if let Some(more) = self.more.of.get(&record.key[0]) {
                for (&column, &value) in self.more.columns.iter().zip(more) {
                    row.cells[column] = value;
                }
            }
            for (&column, &key) in keys.iter().zip(&record.key) {
                row.cells[column] = key;
            }
            if let Some(code) = code {
                row.code.clone_from(&record.texts[code]);
            }
            rows.push(row);
        }
        let held = |c: usize| {
            keys.contains(&c) || fields.iter().any(|f| f.0 == c) || self.more.columns.contains(&c)
        };
        let unheld: Vec<usize> = (0..self.data.columns.len())
            .filter(|&c| !held(c) && self.data.columns[c] != CODE && Some(c) != prices[1])
            .collect();
        self.note_new(old, new, places, &unheld, notes);
        if self.spec.keyed.is_none() {
            return Ok(rows);
        }
        let taken: HashSet<usize> = places.iter().flatten().copied().collect();
        let now: HashSet<&[i64]> = new.iter().map(|r| r.key.as_slice()).collect();
        let mut last: HashMap<&[i64], usize> = HashMap::new();
        for (i, record) in old.iter().enumerate() {
            last.insert(&record.key, i);
        }
        let keep = |i: usize| {
            let key = old[i].key.as_slice();
            // Every row of a removed record's key goes with it.
            !taken.contains(&i) && (!self.holds(key) || (last[key] != i && now.contains(key)))
        };
        let kept = |i: usize| keep(i).then(|| self.data.rows[i].clone());
        Ok(woven(rows, places, old.len(), kept))
    }

    /// Notes the rows whose columns outside the table document (`unheld`, and the spec's `unkept`) are 0, being new,
    /// or come from a row with another id.
    fn note_new(
        &self,
        old: &[Record],
        new: &[&Record],
        places: &[Option<usize>],
        unheld: &[usize],
        notes: &mut Vec<String>,
    ) {
        let unkept = self.spec.unkept.iter().map(|&c| c.to_owned());
        // A column the file gives no name is named by its place.
        let others = unheld.iter().map(|&c| match self.data.columns[c].as_str() {
            "" => format!("the unnamed column {}", c + 1),
            name => name.to_owned(),
        });
        let columns: Vec<String> = unkept.chain(others).collect();
        if columns.is_empty() {
            return;
        }
        let id = |r: &Record| {
            let key: Vec<String> = r.key.iter().map(i64::to_string).collect();
            key.join(":")
        };
        let (mut made, mut renamed) = (Vec::new(), Vec::new());
        for (record, place) in new.iter().zip(places) {
            match place.map(|i| (&old[i], &self.data.rows[i])) {
                None => made.push(id(record)),
                Some((was, row)) => {
                    if was.key != record.key && unheld.iter().any(|&c| row.cells[c] != 0) {
                        renamed.push(format!("{} from {}", id(record), id(was)));
                    }
                }
            }
        }
        let file = self.file.name();
        if !made.is_empty() {
            notes.push(format!(
                "{} new rows in {file} ({}): the columns the table does not keep are 0 ({})",
                made.len(),
                sample(&made),
                sample(&columns)
            ));
        }
        if !renamed.is_empty() {
            notes.push(format!(
                "{} rows in {file} with a new id took the columns the table does not keep from the row in their place ({}): {}",
                renamed.len(),
                sample(&renamed),
                sample(&columns)
            ));
        }
    }

    fn text_rows(
        &self,
        texts: &Texts,
        old: &[Record],
        new: &[&Record],
        places: &[Option<usize>],
    ) -> Vec<(Key, Vec<Text>)> {
        let by_key: HashMap<&[i64], usize> = texts
            .rows
            .iter()
            .enumerate()
            .map(|(i, (key, _))| (key.as_slice(), i))
            .collect();
        let now: HashSet<&[i64]> = new.iter().map(|r| r.key.as_slice()).collect();
        let removed: HashSet<&[i64]> = old
            .iter()
            .map(|r| r.key.as_slice())
            .filter(|key| self.holds(key) && !now.contains(key))
            .collect();
        let columns: Vec<Option<usize>> = self
            .spec
            .texts
            .iter()
            .map(|name| texts.columns.iter().position(|c| c == name))
            .collect();
        let (mut rows, mut at, mut done) = (Vec::new(), Vec::new(), HashSet::new());
        for (record, place) in new.iter().zip(places) {
            let row = by_key.get(record.key.as_slice()).copied();
            // A row without texts gets one only when there is something to say.
            let mut own = record.texts.iter().zip(&columns);
            let silent = row.is_none()
                && place.is_some_and(|i| old[i].key == record.key)
                && own.all(|(text, column)| column.is_none() || text.is_empty());
            if silent || !done.insert(record.key.as_slice()) {
                continue;
            }
            let mut strings = row.map_or_else(
                || vec![Vec::new(); texts.columns.len()],
                |i| texts.rows[i].1.clone(),
            );
            for (text, column) in record.texts.iter().zip(&columns) {
                if let Some(column) = column {
                    strings[*column].clone_from(text);
                }
            }
            rows.push((record.key.clone(), strings));
            at.push(row);
        }
        let taken: HashSet<usize> = at.iter().flatten().copied().collect();
        woven(rows, &at, texts.rows.len(), |i| {
            let keep = !taken.contains(&i) && !removed.contains(texts.rows[i].0.as_slice());
            keep.then(|| texts.rows[i].clone())
        })
    }

    /// Reads the made rows again: notes the records with a value no column holds, refuses any other difference.
    fn read_back(
        &self,
        data: &Data,
        text: &Option<(&'a Held, Texts)>,
        new: &[&Record],
        notes: &mut Vec<String>,
    ) -> Result<()> {
        let again = Self {
            spec: Spec {
                fields: self.spec.fields.clone(),
                texts: self.spec.texts.clone(),
                ..self.spec
            },
            file: self.file,
            data: data.clone(),
            text: text.clone(),
            more: More::default(),
        };
        let again = again.records()?;
        let mut found: HashMap<&[i64], VecDeque<&Record>> = HashMap::new();
        for record in again.iter().filter(|r| self.holds(&r.key)) {
            let records = found.entry(&record.key).or_default();
            if self.spec.keyed.is_some() {
                records.clear();
            }
            records.push_back(record);
        }
        let (mut other, mut lost) = (Vec::new(), Vec::new());
        for record in new {
            let read = found
                .get_mut(record.key.as_slice())
                .and_then(VecDeque::pop_front)
                .ok_or_else(|| FormatError::invalid("a row was not written"))?;
            if read != *record {
                let key: Vec<String> = record.key.iter().map(i64::to_string).collect();
                other.push(key.join(":"));
                let field = |(name, at, width): &'_ (String, usize, usize)| {
                    let of = |r: &Record| read_int(&r.fixed, *at, *width);
                    (of(read) != of(record)).then(|| name.clone())
                };
                let texts = read.texts.iter().zip(&record.texts);
                let texts = self.spec.texts.iter().zip(texts);
                let fields = self.spec.fields.iter().filter_map(field);
                for name in fields.chain(texts.filter(|(_, (a, b))| a != b).map(|(n, _)| n.clone()))
                {
                    if !lost.contains(&name) {
                        lost.push(name);
                    }
                }
            }
        }
        if found.values().any(|left| !left.is_empty()) {
            return Err(FormatError::invalid("a removed row is still there"));
        }
        if self.spec.keyed.is_none() && !again.iter().map(|r| &r.key).eq(new.iter().map(|r| &r.key))
        {
            return Err(FormatError::invalid("the rows are in another order"));
        }
        if !other.is_empty() {
            notes.push(format!(
                "{} rows have a {} that Episode 8 has no place for, so it is left out ({})",
                other.len(),
                lost.join(", "),
                sample(&other)
            ));
        }
        Ok(())
    }
}

/// `rows` in the places they had among `count` old ones, a new one after the row before it; `kept` gives the old rows that
/// stay beside them.
fn woven<T>(
    rows: Vec<T>,
    places: &[Option<usize>],
    count: usize,
    kept: impl Fn(usize) -> Option<T>,
) -> Vec<T> {
    // What stands at each old place; the first entry comes before all of them.
    let mut slots: Vec<Vec<T>> = Vec::new();
    slots.resize_with(count + 1, Vec::new);
    let mut at = 0;
    for (row, place) in rows.into_iter().zip(places) {
        at = place.map_or(at, |i| i + 1);
        slots[at].push(row);
    }
    let mut out = Vec::new();
    for (i, slot) in slots.into_iter().enumerate() {
        out.extend(i.checked_sub(1).and_then(&kept));
        out.extend(slot);
    }
    out
}
