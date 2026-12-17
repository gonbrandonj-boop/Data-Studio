//! Values inside a row that its list shows as columns of their own, read only (they are changed where they are): an
//! NPC's count of goods and of the quests it starts and ends, and its three destinations' names; a skill's level 1.
//! The fields are the readers' own: an NPC's goods, gates, then the two quest lists, and a skill's levels (every level's
//! values; the list shows the first level's).

use super::{CellKind, CellView, ColumnView, Session, Shown, Step, type_name};
use crate::fb::{Object, Schema, Table, Value, Vector};

/// A value inside a row: `list` is the field index of a list in the row, `name` that field's name.
#[derive(Clone, Copy)]
pub(super) enum Inside {
    /// How many rows the list has.
    Count { list: usize, name: &'static str },
    /// Field `field` (of the list's rows, object `object`) of the list's row `at`.
    Nested {
        list: usize,
        name: &'static str,
        at: usize,
        object: usize,
        field: usize,
    },
}

/// The lists whose row counts the NPC list shows, after each list.
const NPC_COUNTS: [&str; 3] = ["shop_items", "start_quests", "end_quests"];
/// A gate keeper's destinations (three of them): the name each shows.
const GATES: (&str, usize, &str) = ("gates", 3, "label");
/// A skill's levels: the first one's values but the level's own id and number, which are the row's,
/// and its name, which is the row's name.
const LEVELS: (&str, &[&str]) = ("levels", &["id", "level", "name"]);

/// The values inside `object`'s rows shown after its field `fi`, in order.
pub(super) fn after(schema: &Schema, object: &Object, fi: usize) -> Vec<Shown> {
    let name = object.fields[fi].name.as_str();
    let nested = |list: &'static str, at: usize, keep: &dyn Fn(&str) -> bool| -> Vec<Shown> {
        let Ok(element) = usize::try_from(object.fields[fi].ty.index) else {
            return Vec::new();
        };
        let Ok(rows) = schema.object(element) else {
            return Vec::new();
        };
        let mut fields: Vec<usize> = rows
            .declared
            .iter()
            .copied()
            .filter(|&f| !rows.fields[f].deprecated && keep(&rows.fields[f].name))
            .collect();
        fields.sort_by_key(|&f| rows.fields[f].id);
        fields
            .into_iter()
            .map(|field| {
                Shown::Inside(Inside::Nested {
                    list: fi,
                    name: list,
                    at,
                    object: element,
                    field,
                })
            })
            .collect()
    };
    match (object.short_name(), name) {
        ("Npc", n) if NPC_COUNTS.contains(&n) => {
            let name = NPC_COUNTS.into_iter().find(|c| *c == n).unwrap_or_default();
            vec![Shown::Inside(Inside::Count { list: fi, name })]
        }
        ("Npc", n) if n == GATES.0 => (0..GATES.1)
            .flat_map(|at| nested(GATES.0, at, &|f| f == GATES.2))
            .collect(),
        ("SkillGroup", n) if n == LEVELS.0 => nested(LEVELS.0, 0, &|f| !LEVELS.1.contains(&f)),
        _ => Vec::new(),
    }
}

impl Session {
    pub(super) fn inside_column(&self, inside: Inside) -> ColumnView {
        let schema = self.schema();
        let (key, ty, kind, note, part_of) = match inside {
            Inside::Count { name, .. } => (
                format!("{name}_count"),
                "uint".to_owned(),
                CellKind::Integer,
                format!("How many rows {name} has: add or remove them there"),
                name,
            ),
            Inside::Nested {
                name,
                at,
                object,
                field,
                ..
            } => match schema.object(object) {
                Ok(rows) => {
                    let f = &rows.fields[field];
                    (
                        format!("{name}[{at}].{}", f.name),
                        type_name(schema, f),
                        self.column_kind(rows, f).0,
                        format!("{} of row {} of {name}: change it there", f.name, at + 1),
                        name,
                    )
                }
                // `after` found the object: kept only so a column is never left out of its row's cells.
                Err(_) => (
                    format!("{name}[{at}]"),
                    "?".to_owned(),
                    CellKind::Integer,
                    String::new(),
                    name,
                ),
            },
        };
        ColumnView {
            step: Some(Step::Field(key.clone())),
            key,
            ty,
            kind,
            editable: false,
            note,
            fixed_len: None,
            part_of: Some(part_of),
            refers: None,
            server: None,
        }
    }

    /// The cell of `inside` in `table`: read only, empty when the row has no such value.
    pub(super) fn inside_cell(&self, table: &Table, inside: Inside) -> CellView {
        match inside {
            Inside::Count { list, .. } => {
                let n = match &table.fields[list] {
                    Some(Value::Vector(v)) => {
                        let field = self
                            .schema()
                            .object(table.object)
                            .map(|o| self.struct_size(&o.fields[list]));
                        v.len(field.unwrap_or(1))
                    }
                    _ => 0,
                };
                CellView::new(n.to_string(), CellKind::Integer, false, false)
            }
            Inside::Nested {
                list,
                at,
                object,
                field,
                ..
            } => match &table.fields[list] {
                Some(Value::Vector(Vector::Tables(rows))) if at < rows.len() => {
                    let mut cell = self.table_cell(&rows[at], field);
                    cell.editable = false;
                    cell
                }
                _ => {
                    let kind = self.schema().object(object).map_or(CellKind::Integer, |o| {
                        self.column_kind(o, &o.fields[field]).0
                    });
                    CellView::new(String::new(), kind, true, false)
                }
            },
        }
    }
}
