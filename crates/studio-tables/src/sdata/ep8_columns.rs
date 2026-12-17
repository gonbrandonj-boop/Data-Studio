//! The columns of an Episode 8 `DBMonsterData.SData` that the 31 bytes of a Monster.SData record have no place for, as
//! fields of the studio's own list of the file: what a server keeps in `Mobs` and `MobItems`, the colour, and whatever
//! else the file's header names. A field goes by the column's name in [`super::ep8_monsters`]. The list's layout gets
//! them in the caller's store, so a save reads the file back with them.

use std::collections::HashMap;
use std::sync::Arc;

use super::ep8::{CODE, Data, Held, More};
use super::ep8_monsters::names_of;
use super::ep8_tables::MONSTER_WIDE;
use super::fields::{object_of, set_int, signed_of, tables_mut, tables_of};
use super::monster::{COLOUR_SLOTS, SERVER_SLOTS};
use super::monster_ex::COLUMNS;
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Scalar, Schema, Table, Type, Value};
use crate::tables::{LayoutStore, TableDocument, legacy_layout};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod real_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

const MONSTER: &str = "Monster";
const LIST: &str = "monsters";

/// The columns whose official files hold more than the server's one or two bytes of them (the US and the Chinese
/// client's: `exp` up to 750,000, `ai` up to 288, `resistskill1` up to 641).
const LARGER: &[&str] = &[
    "exp",
    "ai",
    "money1",
    "money2",
    "sp",
    "mp",
    "dex",
    "wis",
    "luc",
    "defense",
    "magic",
    "resistskill1",
    "resistskill2",
    "resistskill3",
    "resistskill4",
    "resistskill5",
    "resistskill6",
    "attackrange3",
    "attack3",
];

/// The data file's columns that are fields read straight from it: where each is, and its field.
fn own_columns(data: &Data, schema: &Schema) -> Result<Vec<(usize, String)>> {
    let monster = schema.object(object_of(schema, MONSTER)?)?;
    let clients = |name: &str| {
        let slots = COLOUR_SLOTS.iter().chain(SERVER_SLOTS);
        monster.field_index(name).is_some()
            && slots.map(|s| s.0).all(|s| s != name)
            && schema.columns.iter().all(|c| c != name)
    };
    let held = super::ep8_tables::monsters().held_whole(&data.columns, MONSTER_WIDE);
    let mut own = Vec::new();
    for (at, name) in names_of(&data.columns).into_iter().enumerate() {
        if held.contains(&at) || data.columns[at] == CODE {
            continue;
        }
        let name = match name.as_str() {
            "questitemid" => "questitem".to_owned(),
            name if clients(name) => format!("{name} (column {})", at + 1),
            _ => name,
        };
        own.push((at, name));
    }
    Ok(own)
}

/// The type of a field that holds every one of `cells`: the column's own when they fit, else a wider one.
fn type_of(own: BaseType, cells: impl Iterator<Item = i64> + Clone) -> Result<BaseType> {
    let fits =
        |base: &BaseType| (cells.clone()).all(|v| Scalar::new(*base, v as u64).as_i64() == Some(v));
    let mut types = [own, BaseType::Int, BaseType::Long].into_iter();
    types
        .find(fits)
        .ok_or_else(|| FormatError::invalid("a number is too large".to_owned()))
}

/// What the server's column `name` holds: its bytes there, but never less than the official files do.
fn servers_type(name: &str) -> BaseType {
    let width = COLUMNS.iter().find(|c| c.0 == name).map(|c| c.2);
    match width.filter(|_| !LARGER.contains(&name)) {
        Some(1) => BaseType::UByte,
        Some(2) => BaseType::UShort,
        _ => BaseType::Int,
    }
}

/// Gives the layout `layout` of `layouts` the fields of the data file `file`, and tells them.
pub(super) fn extend(
    file: &Held,
    layout: u32,
    layouts: &LayoutStore,
) -> Result<(Data, Vec<(usize, String)>)> {
    let data = Data::parse(&file.body)?;
    let names =
        |own: &[(usize, String)]| -> Vec<String> { own.iter().map(|o| o.1.clone()).collect() };
    let mut schema = (*layouts.get(layout)?).clone();
    let mut own = own_columns(&data, &schema)?;
    if !schema.columns.is_empty() && schema.columns != names(&own) {
        // Another file's, with other columns.
        schema = legacy_layout::schema()?;
        own = own_columns(&data, &schema)?;
    }
    let index = object_of(&schema, MONSTER)?;
    let known = std::mem::replace(&mut schema.columns, names(&own));
    let monster = &mut schema.objects[index];
    let mut id = monster.fields.iter().map(|f| f.id + 1).max().unwrap_or(0);
    for (at, name) in &own {
        let cells = data.rows.iter().map(|r| r.cells[*at]);
        match monster.fields.iter_mut().find(|f| f.name == *name) {
            Some(field) => {
                let slot = SERVER_SLOTS.iter().any(|s| s.0 == name);
                let base = match slot && !known.contains(name) {
                    true => servers_type(name),
                    false => field.ty.base,
                };
                field.ty.base = type_of(base, cells)?;
            }
            None => {
                monster.fields.push(Field {
                    name: name.clone(),
                    ty: Type {
                        base: type_of(servers_type(name), cells)?,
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
                });
                id += 1;
            }
        }
    }
    monster.fields.sort_by(|a, b| a.name.cmp(&b.name));
    let mut declared: Vec<usize> = (0..monster.fields.len()).collect();
    declared.sort_by_key(|&i| monster.fields[i].id);
    monster.declared = declared;
    layouts.insert(layout, schema);
    Ok((data, own))
}

/// Gives each monster of `doc` its values of the columns `own`: those of the last row of its id, 0 where there is none.
pub(super) fn fill(doc: &mut TableDocument, data: &Data, own: &[(usize, String)]) -> Result<()> {
    let id = (data.columns.iter().position(|c| c == "id"))
        .ok_or_else(|| FormatError::invalid("DBMonsterData.SData has no id"))?;
    let rows: HashMap<i64, &Vec<i64>> = data.rows.iter().map(|r| (r.cells[id], &r.cells)).collect();
    let schema = doc.schema.clone();
    let object = schema.object(object_of(&schema, MONSTER)?)?;
    let own: Vec<(usize, &str, BaseType)> = (object.fields.iter())
        .flat_map(|f| {
            own.iter()
                .find(|o| o.1 == f.name)
                .map(|o| (o.0, f.name.as_str(), f.ty.base))
        })
        .collect();
    for (i, row) in (0..).zip(tables_mut(&schema, &mut doc.root, LIST)?) {
        for (at, name, base) in &own {
            let value: i64 = rows.get(&i).map_or(0, |cells| cells[*at]);
            let bits = Scalar::from_le(*base, &value.to_le_bytes()).bits;
            set_int(&schema, row, name, bits)?;
        }
    }
    Ok(())
}

/// The monsters' values of the columns that are fields of `doc`, for [`super::ep8::Db::write`].
pub(super) fn values(doc: &TableDocument, data: &Data) -> Result<More> {
    let schema = &*doc.schema;
    if schema.columns.is_empty() {
        return Ok(More::default());
    }
    let mut own = own_columns(data, schema)?;
    own.retain(|(_, name)| schema.columns.contains(name));
    let rows = tables_of(schema, &doc.root, LIST)?;
    let of = (0i64..).zip(rows).map(|(id, row)| {
        let values = own.iter().map(|(_, name)| signed_of(schema, row, name));
        Ok((id, values.collect::<Result<_>>()?))
    });
    Ok(More {
        of: of.collect::<Result<_>>()?,
        columns: own.into_iter().map(|o| o.0).collect(),
    })
}

/// `doc`, a monster list, with the fields of `to`, the layout of another one with other columns: a number goes to the
/// field of its name. One the field cannot hold stays as wide as it was, to be shown and refused; a list of an older
/// file has the low byte of an attack's skill and an AI, as its file does. The layout still names the columns `doc` had.
pub(crate) fn monsters_as(mut doc: TableDocument, to: &Schema) -> Result<TableDocument> {
    let from = doc.schema.clone();
    doc.schema = Arc::new(Schema {
        columns: from.columns.clone(),
        ..to.clone()
    });
    let index = object_of(to, MONSTER)?;
    let (had, has) = (from.object(object_of(&from, MONSTER)?)?, to.object(index)?);
    for row in tables_mut(&from, &mut doc.root, LIST)? {
        let mut made = Table::new(index, has.fields.len());
        for (field, value) in has.fields.iter().zip(&mut made.fields) {
            let cut = to.columns.is_empty() && MONSTER_WIDE.contains(&field.name.as_str());
            let was = had.field_index(&field.name);
            *value = was.and_then(|at| row.fields[at].take()).map(|v| match v {
                Value::Scalar(s) if s.base != field.ty.base => {
                    let n = s.as_i64().unwrap_or_default();
                    let own = Scalar::from_le(field.ty.base, &n.to_le_bytes());
                    Value::Scalar(if cut || own.as_i64() == Some(n) {
                        own
                    } else {
                        s
                    })
                }
                other => other,
            });
        }
        *row = made;
    }
    Ok(doc)
}
