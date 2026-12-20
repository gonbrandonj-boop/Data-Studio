//! A server map (`.svmap`, [`crate::world::svmap`]) as a document of the grid: its lists in a schema made here, with every
//! stored value a field, kept by its bits. The size and the walls are not in the document: [`write`] takes them from the
//! opened file.

use std::sync::LazyLock;

use super::document::TableDocument;
use super::labels::{
    CellLabel, Formula, LabelSource, LabelState, RefRule, Target, reference_label,
};
use super::rules::{FieldKind, FieldRule, Identity, RootRules, RowRule, f, r};
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Object, Scalar, Schema, Table, Type, Value, Vector};
use crate::sdata::fields::{int_of, tables_of};
use crate::world::svmap::{
    self, CellObject, MonsterArea, NamedArea, Npc, Portal, RespawnArea, ServerMap,
};

/// The id of the schema made here.
const SCHEMA_ID: &str = "vMAP";

/// The server's `entries2`: no shipped map has a row, so the list has a tab only when it has one.
pub(super) const OBJECTS_LIST: &str = "objects";

const OBJECTS_NOTE: &str = "no map of the game has one";
const UNREAD_NOTE: &str = "the server never reads it";
const PORTAL_ROWS: &str = "the client asks the server for a portal by its row";
enum Column {
    Number(BaseType),
    /// A list of rows of this type.
    Rows(usize),
}
use BaseType::{Float, Int, UByte, UInt, UShort};
use Column::{Number, Rows};

// The places of the types in `TYPES`.
const AREA: usize = 1;
const MONSTER: usize = 2;
const NPC: usize = 3;
const POINT: usize = 4;
const PORTAL: usize = 5;
const RESPAWN: usize = 6;
const BOX: usize = 7;
const LADDER: usize = 8;
const NAMED: usize = 9;
const OBJECT: usize = 10;

/// The document's types, the root first, with their columns in the grid's order.
const TYPES: [(&str, &[(&str, Column)]); 11] = [
    (
        "ServerMap",
        &[
            ("monster_areas", Rows(AREA)),
            ("npcs", Rows(NPC)),
            ("portals", Rows(PORTAL)),
            ("respawn_areas", Rows(RESPAWN)),
            ("ladders", Rows(LADDER)),
            ("named_areas", Rows(NAMED)),
            (OBJECTS_LIST, Rows(OBJECT)),
        ],
    ),
    (
        "MonsterArea",
        &[
            ("monsters", Rows(MONSTER)),
            ("x0", Number(Float)),
            ("z0", Number(Float)),
            ("x1", Number(Float)),
            ("z1", Number(Float)),
            ("y0", Number(Float)),
            ("y1", Number(Float)),
        ],
    ),
    (
        "AreaMonster",
        &[("mob_id", Number(Int)), ("count", Number(UInt))],
    ),
    (
        "MapNpc",
        &[
            ("type", Number(UInt)),
            ("id", Number(UInt)),
            ("points", Rows(POINT)),
        ],
    ),
    (
        "NpcPoint",
        &[
            ("x", Number(Float)),
            ("y", Number(Float)),
            ("z", Number(Float)),
            ("angle", Number(Float)),
        ],
    ),
    (
        "MapPortal",
        &[
            ("map", Number(UInt)),
            ("to_x", Number(Float)),
            ("to_y", Number(Float)),
            ("to_z", Number(Float)),
            ("min_level", Number(UShort)),
            ("max_level", Number(UShort)),
            ("faction", Number(UInt)),
            ("x", Number(Float)),
            ("y", Number(Float)),
            ("z", Number(Float)),
        ],
    ),
    (
        "RespawnArea",
        &[
            ("faction", Number(UInt)),
            ("boxes", Rows(BOX)),
            ("unread", Number(UInt)),
        ],
    ),
    (
        "RespawnBox",
        &[
            ("x0", Number(Float)),
            ("z0", Number(Float)),
            ("x1", Number(Float)),
            ("z1", Number(Float)),
            ("y0", Number(Float)),
            ("y1", Number(Float)),
        ],
    ),
    (
        "MapLadder",
        &[
            ("x", Number(Float)),
            ("y", Number(Float)),
            ("z", Number(Float)),
        ],
    ),
    (
        "NamedArea",
        &[
            ("x0", Number(Float)),
            ("z0", Number(Float)),
            ("x1", Number(Float)),
            ("z1", Number(Float)),
            ("y0", Number(Float)),
            ("y1", Number(Float)),
            ("name", Number(UInt)),
            ("b1", Number(UByte)),
            ("b2", Number(UByte)),
            ("w", Number(UShort)),
        ],
    ),
    (
        "MapObject",
        &[
            ("x", Number(Float)),
            ("y", Number(Float)),
            ("z", Number(Float)),
            ("c", Number(UInt)),
            ("d", Number(UInt)),
        ],
    ),
];

/// What the server does with a value.
fn meaning(of: usize, column: &str) -> &'static str {
    match (of, column) {
        (NPC, "type") => {
            "the type (1 to 13) and the id find the NPC; only type 8, a guard, walks its points"
        }
        (NPC, "points") => "an NPC without a point is left out",
        (PORTAL, "faction") => {
            "0 everyone, 1 Light, 2 Fury, any other number nobody; above 1000 it is the portal's own number, and the \
             server may open it"
        }
        (PORTAL, "min_level") => {
            "the lowest level that may pass; any level when both are 0; the map it leads to can have its own level limit"
        }
        (PORTAL, "max_level") => {
            "the highest level that may pass; any level when both are 0; the server reads 60 as 70; the map it leads to \
             can have its own level limit"
        }
        (RESPAWN, "faction") => {
            "1 Light, 2 Fury, 0 and 3 both, any other number nobody; the dead go to the nearest area that fits or, when \
             none fits, to the first row, whatever its faction; Map.ini may send them elsewhere"
        }
        _ => "",
    }
}

/// Why `column` of type `of` (a list of the root: `column` is the list) is shown only.
fn locked(of: usize, column: &str) -> Option<&'static str> {
    let rows = match TYPES[of].1.iter().find(|c| c.0 == column) {
        Some((_, Rows(rows))) if of == 0 => *rows,
        _ => of,
    };
    match rows {
        OBJECT => Some(OBJECTS_NOTE),
        RESPAWN if column == "unread" => Some(UNREAD_NOTE),
        _ => None,
    }
}

fn field_rule(of: usize, column: &str, kind: &Column) -> Option<FieldRule> {
    let note = meaning(of, column);
    let (kind, note) = match (locked(of, column), kind) {
        (Some(why), _) => (FieldKind::Locked, why),
        (None, Rows(_)) => (FieldKind::Variable, note),
        (None, Number(UByte)) => (FieldKind::UpTo(0xFF), note),
        (None, Number(UShort)) => (FieldKind::UpTo(0xFFFF), note),
        (None, Number(UInt)) => (FieldKind::UpTo(0xFFFF_FFFF), note),
        (None, Number(_)) => return None,
    };
    let column = TYPES[of].1.iter().find(|c| c.0 == column)?.0;
    Some(f(TYPES[of].0, column, kind, note))
}

const REFS: &[RefRule] = &[
    r(
        TYPES[MONSTER].0,
        &["mob_id"],
        Target::Monster,
        Formula::MonsterRow,
    ),
    r(TYPES[NPC].0, &["type", "id"], Target::Npc, Formula::NpcPair),
    r(TYPES[PORTAL].0, &["map"], Target::Map, Formula::MapId),
];

static RULES: LazyLock<Vec<RootRules>> = LazyLock::new(|| vec![rules_of()]);

/// The rules of the server's maps, as [`super::rules::rules_for`] finds them.
pub(super) fn map_rules() -> &'static [RootRules] {
    &RULES
}

fn rules_of() -> RootRules {
    let mut fields = Vec::new();
    for (of, (_, columns)) in TYPES.iter().enumerate() {
        fields.extend(
            columns
                .iter()
                .filter_map(|(c, kind)| field_rule(of, c, kind)),
        );
    }
    let rows: Vec<RowRule> = TYPES[0]
        .1
        .iter()
        .map(|&(field, _)| {
            let (identity, referenced_by) = match (locked(0, field), field) {
                (Some(why), _) => (Identity::ShownOnly { why }, ""),
                (None, "portals") => (Identity::Position, PORTAL_ROWS),
                (None, "ladders") => (Identity::Position, ""),
                (None, "respawn_areas") => (
                    Identity::Free,
                    "the dead go to the first row when no area fits them",
                ),
                _ => (Identity::Free, ""),
            };
            RowRule {
                field,
                identity,
                referenced_by,
                inner: None,
                label: None,
                names: None,
            }
        })
        .collect();
    RootRules {
        schema_id: SCHEMA_ID,
        rows: rows.leak(),
        fields: fields.leak(),
        refs: REFS,
        recipes: &[],
        notes: &[],
        semantic: None,
    }
}

fn schema() -> Schema {
    let objects = TYPES.iter().map(|(name, columns)| {
        let bases = columns.iter().map(|(column, kind)| match kind {
            Number(base) => (*column, *base),
            Rows(_) => (*column, BaseType::Vector),
        });
        let mut made = object(name, bases);
        for (field, (_, kind)) in made.fields.iter_mut().zip(*columns) {
            if let Rows(of) = kind {
                field.ty = Type {
                    base: BaseType::Vector,
                    element: BaseType::Obj,
                    index: *of as i32,
                    fixed_length: 0,
                };
            }
        }
        made
    });
    Schema {
        objects: objects.collect(),
        root_table: None,
        old_client: false,
        columns: Vec::new(),
    }
}

/// A number of any base by its bits. As an edit leaves it (`Session::value_edit`), 0 is not stored; -0.0 is.
fn number(base: BaseType, bits: u32) -> Option<Value> {
    (bits != 0).then(|| Value::Scalar(Scalar::new(base, u64::from(bits))))
}

fn float(v: f32) -> Option<Value> {
    number(Float, v.to_bits())
}

fn list<T>(rows: &[T], row: impl Fn(&T) -> Table) -> Option<Value> {
    Some(Value::Vector(Vector::Tables(
        rows.iter().map(row).collect(),
    )))
}

fn table(of: usize, fields: Vec<Option<Value>>) -> Table {
    let mut table = Table::new(of, 0);
    table.fields = fields;
    table
}

/// x0 y0 z0 x1 y1 z1 as the columns x0 z0 x1 z1 y0 y1.
fn corners(c: &[f32; 6]) -> Vec<Option<Value>> {
    [c[0], c[2], c[3], c[5], c[1], c[4]].map(float).into()
}

/// The map `bytes` as a document. Refused as [`svmap::read`] refuses it.
pub fn open(bytes: &[u8]) -> Result<TableDocument> {
    let map = svmap::read(bytes)?;
    let areas = list(&map.areas, |a| {
        let monsters = list(&a.monsters, |&(id, count)| {
            table(MONSTER, vec![number(Int, id as u32), number(UInt, count)])
        });
        let mut fields = corners(&a.corners);
        fields.insert(0, monsters);
        table(AREA, fields)
    });
    let npcs = list(&map.npcs, |n| {
        let points = list(&n.points, |p| table(POINT, p.map(float).into()));
        table(NPC, vec![number(UInt, n.kind), number(UInt, n.id), points])
    });
    let portals = list(&map.portals, |p| {
        let mut fields = vec![number(UInt, p.map)];
        fields.extend(p.to.map(float));
        fields.push(number(UShort, u32::from(p.min_level)));
        fields.push(number(UShort, u32::from(p.max_level)));
        fields.push(number(UInt, p.faction));
        fields.extend(p.at.map(float));
        table(PORTAL, fields)
    });
    let respawns = list(&map.respawns, |z| {
        let boxes = list(&z.boxes, |b| table(BOX, corners(b)));
        let (faction, unread) = (number(UInt, z.faction), number(UInt, z.unread));
        table(RESPAWN, vec![faction, boxes, unread])
    });
    let ladders = list(&map.ladders, |l| table(LADDER, l.map(float).into()));
    let named = list(&map.named, |n| {
        let mut fields = corners(&n.corners);
        fields.push(number(UInt, n.name));
        fields.push(number(UByte, u32::from(n.b1)));
        fields.push(number(UByte, u32::from(n.b2)));
        fields.push(number(UShort, u32::from(n.w)));
        table(NAMED, fields)
    });
    let objects = list(&map.objects, |o| {
        let mut fields = Vec::from(o.at.map(float));
        fields.extend([number(UInt, o.c), number(UInt, o.d)]);
        table(OBJECT, fields)
    });
    let lists = vec![areas, npcs, portals, respawns, ladders, named, objects];
    let mut id = [0; 4];
    id.copy_from_slice(SCHEMA_ID.as_bytes());
    Ok(TableDocument::in_memory(id, schema(), table(0, lists)))
}

/// A row of the document, read by its columns' names.
#[derive(Clone, Copy)]
struct Row<'a>(&'a Schema, &'a Table);

impl<'a> Row<'a> {
    fn number(self, column: &str) -> Result<u32> {
        Ok(int_of(self.0, self.1, column)? as u32)
    }

    fn floats<const N: usize>(self, columns: [&str; N]) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for (v, column) in out.iter_mut().zip(columns) {
            *v = f32::from_bits(self.number(column)?);
        }
        Ok(out)
    }

    fn corners(self) -> Result<[f32; 6]> {
        self.floats(["x0", "y0", "z0", "x1", "y1", "z1"])
    }

    fn rows<T>(self, list: &str, row: impl Fn(Row<'a>) -> Result<T>) -> Result<Vec<T>> {
        let tables = tables_of(self.0, self.1, list)?;
        tables.iter().map(|t| row(Row(self.0, t))).collect()
    }
}

/// The map `doc` holds, with the size and the walls of `opened`, the file it was opened from.
pub fn map_of(doc: &TableDocument, opened: &[u8]) -> Result<ServerMap> {
    let ServerMap { size, walls, .. } = svmap::read(opened)?;
    let root = Row(&doc.schema, &doc.root);
    Ok(ServerMap {
        size,
        walls,
        objects: root.rows(OBJECTS_LIST, |o| {
            Ok(CellObject {
                at: o.floats(["x", "y", "z"])?,
                c: o.number("c")?,
                d: o.number("d")?,
            })
        })?,
        ladders: root.rows("ladders", |l| l.floats(["x", "y", "z"]))?,
        areas: root.rows("monster_areas", |a| {
            Ok(MonsterArea {
                corners: a.corners()?,
                monsters: a.rows("monsters", |m| {
                    Ok((m.number("mob_id")? as i32, m.number("count")?))
                })?,
            })
        })?,
        npcs: root.rows("npcs", |n| {
            Ok(Npc {
                kind: n.number("type")?,
                id: n.number("id")?,
                points: n.rows("points", |p| p.floats(["x", "y", "z", "angle"]))?,
            })
        })?,
        portals: root.rows("portals", |p| {
            Ok(Portal {
                at: p.floats(["x", "y", "z"])?,
                faction: p.number("faction")?,
                min_level: p.number("min_level")? as u16,
                max_level: p.number("max_level")? as u16,
                map: p.number("map")?,
                to: p.floats(["to_x", "to_y", "to_z"])?,
            })
        })?,
        respawns: root.rows("respawn_areas", |z| {
            Ok(RespawnArea {
                faction: z.number("faction")?,
                unread: z.number("unread")?,
                boxes: z.rows("boxes", Row::corners)?,
            })
        })?,
        named: root.rows("named_areas", |n| {
            Ok(NamedArea {
                corners: n.corners()?,
                name: n.number("name")?,
                b1: n.number("b1")? as u8,
                b2: n.number("b2")? as u8,
                w: n.number("w")? as u16,
            })
        })?,
    })
}

/// The file of `doc`, read again before it is returned; `opened` as in [`map_of`].
pub fn write(doc: &TableDocument, opened: &[u8]) -> Result<Vec<u8>> {
    let bytes = svmap::write(&map_of(doc, opened)?);
    // Compared as bytes: a map with a NaN in it is not equal to itself.
    if svmap::write(&svmap::read(&bytes)?) != bytes {
        return Err(FormatError::invalid(
            "svmap: the file does not read back as it was written",
        ));
    }
    Ok(bytes)
}

/// Refuses `candidate` as the file to save of `doc` unless it is that map, whole and nothing else: it must read as a
/// server map ([`svmap::read`] refuses one cut short and one with bytes after its last list) and be, byte for byte,
/// the file `doc` writes ([`write`]). Every byte of the layout is a value, so a byte changed is a value changed: one
/// that still reads is told apart here. Run on the bytes about to be saved, and again on what the disk holds of them.
pub fn verify(doc: &TableDocument, opened: &[u8], candidate: &[u8]) -> Result<()> {
    svmap::read(candidate).map_err(|e| {
        FormatError::invalid(format!(
            "svmap: the file to save does not read as a server map ({e})"
        ))
    })?;
    let want = write(doc, opened)?;
    if candidate == want {
        return Ok(());
    }
    let same = candidate.iter().zip(&want).take_while(|(a, b)| a == b);
    Err(FormatError::invalid(format!(
        "svmap: the file to save is not the map as it was edited: it differs from byte {} on ({} bytes, where the map \
         gives {})",
        same.count(),
        candidate.len(),
        want.len()
    )))
}

pub(super) fn is_map(schema_id: &str) -> bool {
    schema_id == SCHEMA_ID
}

/// What is in a row's lists and what the server makes of its values, each with its column; nothing for other documents.
pub(super) fn map_labels(
    schema_id: &str,
    schema: &Schema,
    row: &Table,
    source: &dyn LabelSource,
) -> Vec<(&'static str, CellLabel)> {
    if !is_map(schema_id) {
        return Vec::new();
    }
    let label = label_of(Row(schema, row), source);
    label.ok().flatten().into_iter().collect()
}

fn label_of(row: Row, source: &dyn LabelSource) -> Result<Option<(&'static str, CellLabel)>> {
    let mut state = LabelState::Resolved;
    let (column, text, detail) = match row.1.object {
        AREA => {
            let monsters = row.rows("monsters", |m| {
                Ok((m.number("mob_id")?, m.number("count")?))
            })?;
            // Every monster, not the first few: the filter reads this text.
            let names = monsters.iter().map(|&(id, count)| {
                let key = [u64::from(id)];
                let found = reference_label(Target::Monster, Formula::MonsterRow, &key, source);
                match found {
                    Some(l) if l.state != LabelState::Unresolved && !l.text.is_empty() => {
                        format!("{} x{count}", l.text)
                    }
                    other => {
                        if other.is_some_and(|l| l.state == LabelState::Unresolved) {
                            state = LabelState::Unresolved;
                        }
                        format!("{} x{count}", id as i32)
                    }
                }
            });
            ("monsters", names.collect::<Vec<_>>().join(", "), None)
        }
        NPC => {
            let points = row.rows("points", |p| p.floats(["x", "z"]))?;
            let first = points.first().map_or_else(String::new, |p| {
                format!("{}, {}", p[0].trunc(), p[1].trunc())
            });
            let more = match points.len() {
                0 | 1 => String::new(),
                n => format!(" ({n} points)"),
            };
            ("points", first + more.as_str(), None)
        }
        POINT => {
            let [angle] = row.floats(["angle"])?;
            // The server keeps the whole degrees.
            let text = match angle.is_finite() {
                true => format!("{}°", svmap::degrees(angle) as i32),
                false => String::new(),
            };
            ("angle", text, None)
        }
        PORTAL => {
            let stored = row.number("max_level")? as u16;
            let read = svmap::read_max_level(stored);
            let text = match read == stored {
                true => String::new(),
                false => format!("read as {read}"),
            };
            let detail = format!("the server reads a highest level of {stored} as {read}");
            ("max_level", text, Some(detail))
        }
        _ => return Ok(None),
    };
    let label = CellLabel {
        text,
        state,
        detail,
    };
    Ok((!label.text.is_empty()).then_some((column, label)))
}

/// A row type with `fields`, each in lower case.
fn object<'a>(name: &str, fields: impl Iterator<Item = (&'a str, BaseType)>) -> Object {
    let fields: Vec<Field> = fields
        .zip(0u16..)
        .map(|((name, base), id)| Field {
            name: name.to_ascii_lowercase(),
            ty: Type {
                base,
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
        })
        .collect();
    Object {
        name: name.to_owned(),
        declared: (0..fields.len()).collect(),
        fields,
        is_struct: false,
        minalign: 1,
        bytesize: 0,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests;
