//! `Cash.SData`: a record count (its low word is used), then per product 16 bytes of
//! numbers, 24 items of 5 bytes, and three dword-length texts read up to their first NUL.

use super::fields::{
    Slot, bytes_of, cut, exactly, fill, int, new_row, object_of, put_text, read_int, set,
    set_bytes, set_structs, store, stored_text, structs_of, tables_of, take_text, word_count,
    write_int,
};
use super::item::sample;
use crate::binary::ByteReader;
use crate::error::Result;
use crate::fb::{Schema, Table, Value, Vector};

pub const ITEMS: usize = 24;
pub const HEAD: usize = 16 + ITEMS * 5;
/// `CashProductNameCapacity`: the client cuts a longer name.
const NAME_CAPACITY: usize = 0x32;
/// What the note of a name that is too long says ([`from_doc`]), by which a refused save finds it ([`too_long`]).
const LONG_NAME: &str = "the name is longer than";

/// Why a save that would lose a product's name is refused, when the writer's `notes` say a name is too long: the
/// products, the limit in bytes and the way out. `None` when no name is.
pub(super) fn too_long(notes: &[String], page: crate::tables::text::CodePage) -> Option<String> {
    let note = notes.iter().find(|note| note.contains(LONG_NAME))?;
    Some(format!(
        "{note}, so it would not come back as typed. Shorten that name to {NAME_CAPACITY} bytes or fewer: in {} a \
         letter past plain English takes more than one byte",
        page.label()
    ))
}

const SLOTS: &[(&str, Slot)] = &[
    ("unknown08", int(0, 4)),
    ("category", int(4, 4)),
    ("icon", int(8, 4)),
    ("price", int(12, 4)),
];
const ITEM: [&str; 2] = ["item_id", "count"];
/// How the client reads a stored text.
type Read = fn(&[u8]) -> &[u8];
const TEXTS: [(&str, Read); 3] = [("name", cut_name), ("code", cut), ("text90", cut)];

pub(super) fn cut_name(stored: &[u8]) -> &[u8] {
    let name = cut(stored);
    &name[..name.len().min(NAME_CAPACITY)]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashRecord {
    /// The numbers and the items.
    pub head: [u8; HEAD],
    /// The name, the code and the third text, as stored.
    pub texts: [Vec<u8>; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashFile {
    pub products: Vec<CashRecord>,
}

impl CashFile {
    /// Reads a plain body; refused when a record runs past the data (trailing bytes are ignored).
    pub fn parse(plain: &[u8]) -> Result<Self> {
        let mut r = ByteReader::new(plain, "Cash.SData");
        let count = r.u32()? & 0xFFFF;
        let products = (0..count)
            .map(|_| {
                Ok(CashRecord {
                    head: r.array()?,
                    texts: [take_text(&mut r)?, take_text(&mut r)?, take_text(&mut r)?],
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self { products })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = word_count(self.products.len())?.to_vec();
        for p in &self.products {
            out.extend_from_slice(&p.head);
            for text in &p.texts {
                put_text(&mut out, text);
            }
        }
        Ok(out)
    }
}

/// The `CashTable` of `file`, which holds every field.
pub(crate) fn to_doc(file: &CashFile, schema: &Schema) -> Result<Table> {
    let product = object_of(schema, "CashProduct")?;
    let mut rows = Vec::with_capacity(file.products.len());
    for p in &file.products {
        let mut row = new_row(schema, product)?;
        fill(schema, &mut row, &p.head, SLOTS)?;
        for ((name, read), stored) in TEXTS.into_iter().zip(&p.texts) {
            set_bytes(schema, &mut row, name, read(stored))?;
        }
        let items: Vec<[u64; 2]> = p.head[16..]
            .as_chunks::<5>()
            .0
            .iter()
            .map(|c| [read_int(c, 0, 4), read_int(c, 4, 1)])
            .collect();
        set_structs(schema, &mut row, "items", ITEM, &items)?;
        rows.push(row);
    }
    let mut root = new_row(schema, object_of(schema, "CashTable")?)?;
    let rows = Value::Vector(Vector::Tables(rows));
    set(schema, &mut root, "products", rows)?;
    Ok(root)
}

/// Cash.SData for the table document `root`. A text the base reads the same at its row keeps its stored bytes.
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&CashFile>,
    notes: &mut Vec<String>,
) -> Result<CashFile> {
    let mut products = Vec::new();
    let mut long = Vec::new();
    for (i, row) in tables_of(schema, root, "products")?.iter().enumerate() {
        let previous = base.and_then(|b| b.products.get(i));
        let mut head = [0; HEAD];
        store(schema, row, &mut head, SLOTS)?;
        let items = structs_of(schema, row, "items", ITEM)?;
        exactly("items", items.len(), ITEMS)?;
        for (raw, [id, count]) in head[16..].as_chunks_mut::<5>().0.iter_mut().zip(items) {
            write_int(raw, 0, 4, id);
            write_int(raw, 4, 1, count);
        }
        let mut texts = [const { Vec::new() }; 3];
        for (t, (name, read)) in TEXTS.into_iter().enumerate() {
            let text = bytes_of(schema, row, name)?;
            if t == 0 && text.len() > NAME_CAPACITY {
                long.push(i.to_string());
            }
            texts[t] = stored_text(&text, previous.map(|p| p.texts[t].as_slice()), read);
        }
        products.push(CashRecord { head, texts });
    }
    if !long.is_empty() {
        notes.push(format!(
            "products {}: {LONG_NAME} {NAME_CAPACITY} bytes, where the client cuts it",
            sample(&long)
        ));
    }
    Ok(CashFile { products })
}
