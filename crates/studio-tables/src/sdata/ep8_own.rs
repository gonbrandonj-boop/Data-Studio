//! An Episode 8 table the studio has no form for, by the columns its own file names: every column a field of a row,
//! every cell a whole 8-byte number, as the file holds it. Nothing is known of what a column means, so nothing is
//! checked but that a number is one; a save changes only the cells that were changed, and a file nothing changed in
//! comes back byte for byte.

use std::collections::HashSet;

use super::COLS;
use super::ep8::{CODE, Data, Held};
use super::fields::{new_row, object_of, set, tables_of};
use super::{Output, envelope, ep8_file::OWN_COLUMNS};
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Scalar, Schema, Type, Value, Vector};
use crate::tables::{LayoutStore, TableDocument};

const ROW: &str = "Columns";
const TABLE: &str = "ColumnsTable";
const LIST: &str = "records";

/// Why `table`, which `file` holds and which names its own columns, is not opened by them, or `None`.
pub(super) fn refused(file: &Held, table: &Data) -> Option<String> {
    // A save writes Episode 8's own envelope (`Held::with_table`): the older tables' keeps its size and its
    // checksum elsewhere, and its reader would refuse what was written.
    // One the older reader takes is the older tables', whatever its unused header bytes make Episode 8's reader say.
    let whole = file.header.is_some().then(|| file.original().bytes);
    let older =
        |bytes: &Vec<u8>| envelope::open(bytes).is_ok() || envelope::open_db(bytes).is_err();
    if whole.as_ref().is_some_and(older) {
        return Some(
            "its envelope is not the one Episode 8 keeps such a table in (the older tables' has its size and \
             checksum at other places), so a save could not write it back as it was"
                .to_owned(),
        );
    }
    let word = |name: &&String| {
        name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if let Some(name) = table.columns.iter().find(word) {
        return Some(format!(
            "its column {name:?} has no name of letters, digits and _"
        ));
    }
    if table.columns.iter().any(|c| c == CODE) {
        return Some(format!(
            "it has a {CODE} column, which holds text where every other column holds a number"
        ));
    }
    // A paste or an import finds a column by its name in any case: two that differ only so are one to it.
    let mut seen = HashSet::new();
    let twice = |c: &&String| !seen.insert(c.to_ascii_lowercase());
    if let Some(twice) = table.columns.iter().find(twice) {
        return Some(format!(
            "it names the column {twice} twice (capital letters do not tell two columns apart)"
        ));
    }
    if !table.ends_at_its_rows() {
        return Some("more bytes follow its last row than a table's padding".to_owned());
    }
    None
}

/// The table `file` holds, when it is one that is opened by its columns; refused in words when it is not.
fn read(file: &Held) -> Result<Data> {
    let table = Data::parse(&file.body)?;
    match refused(file, &table) {
        Some(why) => Err(FormatError::invalid(format!(
            "it is not opened by its columns: {why}"
        ))),
        None => Ok(table),
    }
}

/// Whether the file `name` of bytes `bytes` is opened by its columns.
pub(super) fn is(name: &str, bytes: &[u8]) -> bool {
    read(&Held::read(name.to_owned(), bytes)).is_ok()
}

fn column(name: &str, id: u16) -> Field {
    Field {
        name: name.to_owned(),
        ty: Type {
            base: BaseType::Long,
            element: BaseType::None,
            index: -1,
            fixed_length: 0,
        },
        id,
        offset: 4 + 2 * id,
        default_integer: 0,
        default_real: 0.0,
        deprecated: false,
        required: false,
        optional: false,
        padding: 0,
        order: None,
    }
}

/// The layout `layout` of `layouts` with `columns` as the fields of a row, in the file's order.
fn with_columns(columns: &[String], layout: u32, layouts: &LayoutStore) -> Result<Schema> {
    let mut schema = (*layouts.get(layout)?).clone();
    let index = object_of(&schema, ROW).map_err(|_| {
        FormatError::invalid(format!(
            "{OWN_COLUMNS} opens only through the studio's built-in layout"
        ))
    })?;
    let row = &mut schema.objects[index];
    row.fields = (0u16..)
        .zip(columns)
        .map(|(id, name)| column(name, id))
        .collect();
    row.fields.sort_by(|a, b| a.name.cmp(&b.name));
    let mut declared: Vec<usize> = (0..row.fields.len()).collect();
    declared.sort_by_key(|&i| row.fields[i].id);
    row.declared = declared;
    // A save through another store of the built-in layout gives it these fields again (`Session::save_bytes`).
    schema.columns = columns.to_vec();
    Ok(schema)
}

/// Where each of `columns` is among a row's fields.
fn places(schema: &Schema, columns: &[String]) -> Result<Vec<usize>> {
    let row = schema.object(object_of(schema, ROW)?)?;
    let place = |name: &String| {
        let at = row.fields.iter().position(|f| f.name == *name);
        at.ok_or_else(|| FormatError::invalid(format!("the table has no column {name}")))
    };
    columns.iter().map(place).collect()
}

/// The table document of `file`, in `layout`, which gets the file's columns as a row's fields in the caller's store.
pub(super) fn open(file: &Held, layout: u32, layouts: &LayoutStore) -> Result<TableDocument> {
    let table = read(file)?;
    let schema = with_columns(&table.columns, layout, layouts)?;
    layouts.insert(layout, schema.clone());
    let record = object_of(&schema, ROW)?;
    let places = places(&schema, &table.columns)?;
    let row = |cells: &[i64]| {
        let mut row = new_row(&schema, record)?;
        // A 0 is the field's default, which a table does not store.
        for (&at, &cell) in places.iter().zip(cells).filter(|(_, cell)| **cell != 0) {
            row.fields[at] = Some(Value::Scalar(Scalar::new(BaseType::Long, cell as u64)));
        }
        Ok(row)
    };
    let rows = table.rows.iter().map(|r| row(&r.cells));
    let rows = rows.collect::<Result<Vec<_>>>()?;
    let mut root = new_row(&schema, object_of(&schema, TABLE)?)?;
    set(
        &schema,
        &mut root,
        LIST,
        Value::Vector(Vector::Tables(rows)),
    )?;
    TableDocument::from_root(COLS, layout, layouts, root)
}

fn whole() -> FormatError {
    FormatError::invalid("a cell is not a whole number")
}

/// `file` with the rows of `doc`, a document [`open`] made of it: refused when `doc` has other columns than the file.
pub(super) fn write(doc: &TableDocument, file: &Held) -> Result<Output> {
    let table = read(file)?;
    let schema = &*doc.schema;
    let fields = &schema.object(object_of(schema, ROW)?)?.fields;
    let held = |name: &String| fields.iter().any(|f| f.name == *name);
    if doc.schema_id != COLS
        || fields.len() != table.columns.len()
        || !table.columns.iter().all(held)
    {
        return Err(FormatError::invalid(
            "the table was opened from a file with other columns than this one names",
        ));
    }
    let places = places(schema, &table.columns)?;
    let cells = |row: &crate::fb::Table| {
        let cell = |&at: &usize| match row.fields.get(at).and_then(Option::as_ref) {
            None => Ok(0),
            Some(Value::Scalar(s)) => s.as_i64().ok_or_else(whole),
            Some(_) => Err(whole()),
        };
        places.iter().map(cell).collect::<Result<Vec<i64>>>()
    };
    let rows = tables_of(schema, &doc.root, LIST)?.iter().map(cells);
    let new = table.with_cells(rows.collect::<Result<_>>()?);
    table.rewritten(file, &new)
}
