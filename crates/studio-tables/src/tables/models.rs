//! The model an item row opens, by the client's own lookup: the item's type picks the table `Item\NN.ITM`, the
//! row's `model` is a record of that table, the record's `mesh` names a file in the table's `meshes`, and the file is
//! `Item\3DO\<mesh>` (the equipped weapon takes the same steps). Ports of the original's item type normalising and
//! character asset path.

use super::item_types::base_item_type;
use super::looks::is_glb;
use super::path::Step;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::file_name::decode_ansi;
#[cfg(test)]
use crate::file_name::encode_ansi;

/// What F6 says on any list without models ([`super::looks::creature_row_look`] has the monsters' and NPCs').
pub const NO_MODELS_HERE: &str =
    "F6 opens the models of items, monsters, NPCs and character table rows";

/// `NormalizeCharacterItemType`: types 38-95 map through the original's table, any
/// other type is itself; 0 (an absent item) has no category.
pub fn normalize_item_type(item_type: u8) -> Option<u8> {
    const TABLE: [u8; 58] = [
        25, 39, 40, 25, 42, 25, 25, 1, 2, 3, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 10, 11, 12, 12, 13, 13,
        14, 15, 16, 17, 18, 19, 20, 21, 16, 17, 18, 19, 20, 21, 78, 79, 80, 31, 32, 33, 34, 35, 36,
        31, 32, 33, 34, 35, 36, 93, 25, 30,
    ];
    match item_type {
        0 => None,
        38..=95 => Some(TABLE[usize::from(item_type) - 38]),
        other => Some(other),
    }
}

/// Why F6 refuses a type that is neither a weapon or shield nor worn with a model ([`super::looks::item_look`]).
pub const NO_OWN_MODEL: &str = "This item type has no model of its own: the game draws none for it";

/// The table of an item type's models: `Item\NN.ITM` for the categories the client attaches to a hand (1-15, and the
/// shields 19 and 34); any other type has none.
pub fn item_model_table(item_type: u8) -> std::result::Result<String, String> {
    match normalize_item_type(item_type) {
        Some(c @ (1..=15 | 19 | 34)) => Ok(format!("Item\\{c:02}.ITM")),
        _ => Err(NO_OWN_MODEL.to_owned()),
    }
}

/// The file `record` of the table opens, as a pack path: model 0 reads `entries[0]` like any index (the client tests
/// the optional's presence, not zero); a record with no mesh is refused.
pub fn item_model_mesh_path(
    record: u32,
    schema: &Schema,
    root: &Table,
) -> std::result::Result<String, String> {
    let mesh = mapping_mesh(schema, root, record as usize).map_err(|e| e.to_string())?;
    let mesh = mesh.ok_or_else(|| format!("the item table has no mesh for model {record}"))?;
    Ok(item_mesh_path(&mesh))
}

/// The texture `record` of the table draws its mesh with, as a pack path: `Item\DDS\<textures[entry.texture]>`. A .3DO
/// names no texture of its own; the client reads the record's (equipped).
/// `None` when the record names none (a negative or out-of-range index: the client draws the mesh white, `:2045-2059`).
pub fn item_model_texture_path(
    record: u32,
    schema: &Schema,
    root: &Table,
) -> std::result::Result<Option<String>, String> {
    let texture = mapping_name(schema, root, record as usize, "texture", "textures")
        .map_err(|e| e.to_string())?;
    Ok(texture.map(|name| format!("Item\\DDS\\{name}")))
}

/// The record's alpha byte, which the client keeps with the mesh and its shader tests. `None` past the entries.
pub fn item_model_alpha(
    record: u32,
    schema: &Schema,
    root: &Table,
) -> std::result::Result<Option<u8>, String> {
    let read = || -> Result<Option<u8>> {
        let Some(entry) = tables(schema, root, "entries")?.get(record as usize) else {
            return Ok(None);
        };
        let alpha = int(schema, entry, "alpha")?;
        u8::try_from(alpha)
            .map(Some)
            .map_err(|_| invalid("alpha is not a byte".to_owned()))
    };
    read().map_err(|e| e.to_string())
}

/// What F6 reads from the record: mesh path, texture path, alpha byte. A `.glb` brings its own texture and alpha.
/// A layout without a readable alpha byte gives
/// `None` (the viewer's own rule), so a model that opened before never starts refusing for a drawing detail.
pub fn item_model_assets(
    record: u32,
    schema: &Schema,
    root: &Table,
) -> std::result::Result<(String, Option<String>, Option<u8>), String> {
    let mesh = item_model_mesh_path(record, schema, root)?;
    if is_glb(&mesh) {
        return Ok((mesh, None, None));
    }
    let texture = item_model_texture_path(record, schema, root)?;
    Ok((
        mesh,
        texture,
        item_model_alpha(record, schema, root).unwrap_or(None),
    ))
}

/// Where a mesh the table names lives: `Item\GLB\<name>` for a `.glb`, else `Item\3DO\<name>`
/// (is a case-blind `.glb` suffix).
pub fn item_mesh_path(name: &str) -> String {
    format!("Item\\{}\\{name}", if is_glb(name) { "GLB" } else { "3DO" })
}

fn invalid(what: String) -> FormatError {
    FormatError::invalid(what)
}

/// A field's slot in `t`, with its schema entry.
pub(super) fn slot<'a>(
    schema: &'a Schema,
    t: &'a Table,
    name: &str,
) -> Result<(Option<&'a Value>, i64)> {
    let object = schema.object(t.object)?;
    let i = object
        .field_index(name)
        .ok_or_else(|| invalid(format!("{} has no field {name}", object.name)))?;
    Ok((
        t.fields.get(i).and_then(Option::as_ref),
        object.fields[i].default_integer,
    ))
}

/// An integer field; an absent one reads its default.
pub fn int(schema: &Schema, t: &Table, name: &str) -> Result<i64> {
    match slot(schema, t, name)? {
        (Some(Value::Scalar(s)), _) => s
            .as_i64()
            .ok_or_else(|| invalid(format!("{name} is not an integer"))),
        (None, default) => Ok(default),
        _ => Err(invalid(format!("{name} is not an integer"))),
    }
}

/// A list of scalars as its raw bytes; an absent one is empty.
pub fn bytes<'a>(schema: &'a Schema, t: &'a Table, name: &str) -> Result<&'a [u8]> {
    match slot(schema, t, name)?.0 {
        Some(Value::Vector(Vector::Scalars { bytes, .. })) => Ok(bytes),
        None => Ok(&[]),
        _ => Err(invalid(format!("{name} is not a list of numbers"))),
    }
}

/// A Windows-1252 name kept as bytes.
pub(super) fn name_bytes(schema: &Schema, t: &Table, name: &str) -> Result<String> {
    bytes(schema, t, name).map(decode_ansi)
}

pub fn tables<'a>(schema: &'a Schema, t: &'a Table, name: &str) -> Result<&'a [Table]> {
    match slot(schema, t, name)?.0 {
        Some(Value::Vector(Vector::Tables(v))) => Ok(v),
        None => Ok(&[]),
        _ => Err(invalid(format!("{name} is not a list of tables"))),
    }
}

/// `entries[record].mesh` as a name in `meshes`: `None` past the end of the entries
/// and for a negative or out-of-range mesh (the client draws nothing then).
pub fn mapping_mesh(schema: &Schema, root: &Table, record: usize) -> Result<Option<String>> {
    mapping_name(schema, root, record, "mesh", "meshes")
}

/// `entries[record].<index>` as a name in the list `names`: `None` past the end of the entries and for a negative or
/// out-of-range index.
pub(super) fn mapping_name(
    schema: &Schema,
    root: &Table,
    record: usize,
    index: &str,
    names: &str,
) -> Result<Option<String>> {
    let Some(entry) = tables(schema, root, "entries")?.get(record) else {
        return Ok(None);
    };
    let at = int(schema, entry, index)?;
    let Some(name) = usize::try_from(at)
        .ok()
        .and_then(|m| tables(schema, root, names).ok()?.get(m))
    else {
        return Ok(None);
    };
    name_bytes(schema, name, "bytes").map(Some)
}

/// The item type ([`base_item_type`]) and model of row `row` of the items list: `Err` with the reason when `schema_id`/`list` is not the
/// item table's `items`, or the row is not there.
pub fn item_row_model(
    schema_id: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
) -> std::result::Result<(u8, u32), String> {
    if schema_id != "ITEM" || !matches!(list, [Step::Field(f)] if f == "items") {
        return Err(NO_MODELS_HERE.to_owned());
    }
    let read = || -> Result<(u8, u32)> {
        let item = tables(schema, root, "items")?
            .get(row)
            .ok_or_else(|| invalid(format!("row {row} is not in the list")))?;
        let key = u16::try_from(int(schema, item, "key")?)
            .map_err(|_| invalid("key is not 16 bits".to_owned()))?;
        let model = u32::try_from(int(schema, item, "model")?)
            .map_err(|_| invalid("model is negative".to_owned()))?;
        Ok((base_item_type(schema, (key >> 8) as u8), model))
    };
    read().map_err(|e| e.to_string())
}

#[cfg(test)]
pub(super) mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::fb::{BaseType, Field, Object, Scalar, Type};

    pub fn field(name: &str, base: BaseType, element: BaseType, index: i32, id: u16) -> Field {
        Field {
            name: name.to_owned(),
            ty: Type {
                base,
                element,
                index,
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

    pub fn object(name: &str, fields: Vec<Field>) -> Object {
        let declared = (0..fields.len()).collect();
        Object {
            name: name.to_owned(),
            fields,
            is_struct: false,
            minalign: 1,
            bytesize: 0,
            declared,
        }
    }

    /// A Mapping table: `meshes` names, and one entry per `mesh` index (no texture).
    fn mapping(names: &[&str], entry_meshes: &[i32]) -> (Schema, Table) {
        let entries: Vec<(i32, i32, i32)> = entry_meshes.iter().map(|&m| (m, -1, 0)).collect();
        textured_mapping(names, &[], &entries)
    }

    /// A Mapping table: `meshes` and `textures` names, and one entry per (`mesh`, `texture`, `alpha`).
    fn textured_mapping(
        meshes: &[&str],
        textures: &[&str],
        entries: &[(i32, i32, i32)],
    ) -> (Schema, Table) {
        let schema = Schema {
            objects: vec![
                object(
                    "Mapping",
                    vec![
                        field("meshes", BaseType::Vector, BaseType::Obj, 1, 0),
                        field("entries", BaseType::Vector, BaseType::Obj, 2, 1),
                        field("textures", BaseType::Vector, BaseType::Obj, 1, 2),
                    ],
                ),
                object(
                    "Name",
                    vec![field("bytes", BaseType::Vector, BaseType::UByte, -1, 0)],
                ),
                object(
                    "MappingEntry",
                    vec![
                        field("mesh", BaseType::Int, BaseType::None, -1, 0),
                        field("texture", BaseType::Int, BaseType::None, -1, 1),
                        field("alpha", BaseType::Int, BaseType::None, -1, 2),
                    ],
                ),
            ],
            root_table: None,
            old_client: false,
            columns: Vec::new(),
        };
        let name = |n: &&str| {
            let mut t = Table::new(1, 1);
            t.fields[0] = Some(Value::Vector(Vector::Scalars {
                base: BaseType::UByte,
                bytes: encode_ansi(n).unwrap(),
            }));
            t
        };
        let int = |v: i32| {
            Some(Value::Scalar(Scalar::new(
                BaseType::Int,
                u64::from(v as u32),
            )))
        };
        let entry = |&(m, t, a): &(i32, i32, i32)| {
            let mut e = Table::new(2, 3);
            e.fields[0] = int(m);
            e.fields[1] = int(t);
            e.fields[2] = int(a);
            e
        };
        let mut root = Table::new(0, 3);
        root.fields[0] = Some(Value::Vector(Vector::Tables(
            meshes.iter().map(name).collect(),
        )));
        root.fields[1] = Some(Value::Vector(Vector::Tables(
            entries.iter().map(entry).collect(),
        )));
        root.fields[2] = Some(Value::Vector(Vector::Tables(
            textures.iter().map(name).collect(),
        )));
        (schema, root)
    }

    #[test]
    fn item_types_normalise_to_the_client_attachment_categories() {
        assert_eq!(normalize_item_type(45), Some(1));
        assert_eq!(normalize_item_type(65), Some(15));
        assert_eq!(normalize_item_type(69), Some(19));
        assert_eq!(normalize_item_type(84), Some(34));
        assert_eq!(normalize_item_type(5), Some(5));
        assert_eq!(normalize_item_type(0), None);
        assert_eq!(item_model_table(45).unwrap(), "Item\\01.ITM");
        assert_eq!(item_model_table(84).unwrap(), "Item\\34.ITM");
        assert_eq!(item_model_table(66).unwrap_err(), NO_OWN_MODEL);
        assert_eq!(item_model_table(181).unwrap_err(), NO_OWN_MODEL); // the client leaves 181: no model
        assert_eq!(item_model_table(0).unwrap_err(), NO_OWN_MODEL);
    }

    #[test]
    fn item_mesh_paths_follow_the_glb_rule() {
        assert_eq!(item_mesh_path("Sword01.3DO"), "Item\\3DO\\Sword01.3DO");
        assert_eq!(item_mesh_path("bow.GLB"), "Item\\GLB\\bow.GLB");
    }

    #[test]
    fn mapping_mesh_reads_the_entry_of_the_record() {
        let (schema, root) = mapping(&["a.3DO", "b.3DO"], &[1, -1, 0, 7]); // each entry's mesh
        assert_eq!(
            mapping_mesh(&schema, &root, 0).unwrap().as_deref(),
            Some("b.3DO")
        );
        assert_eq!(mapping_mesh(&schema, &root, 1).unwrap(), None);
        assert_eq!(
            mapping_mesh(&schema, &root, 2).unwrap().as_deref(),
            Some("a.3DO")
        );
        assert_eq!(mapping_mesh(&schema, &root, 3).unwrap(), None);
        assert_eq!(mapping_mesh(&schema, &root, 4).unwrap(), None);
    }

    #[test]
    fn only_the_items_list_has_item_models() {
        let (schema, root) = mapping(&[], &[]);
        let list = [Step::Field("items".to_owned())];
        assert_eq!(
            item_row_model("MONS", &schema, &root, &list, 0).unwrap_err(),
            NO_MODELS_HERE
        );
        assert_eq!(
            item_row_model(
                "ITEM",
                &schema,
                &root,
                &[Step::Field("other".to_owned())],
                0
            )
            .unwrap_err(),
            NO_MODELS_HERE
        );
    }

    #[test]
    fn model_zero_is_a_record_like_any_other() {
        let (schema, root) = mapping(&["a.3DO", "b.3DO"], &[1, 0]);
        let path = |record| item_model_mesh_path(record, &schema, &root);
        assert_eq!(path(0).unwrap(), "Item\\3DO\\b.3DO");
        assert_eq!(path(1).unwrap(), "Item\\3DO\\a.3DO");
    }

    #[test]
    fn a_missing_mesh_is_refused_and_a_glb_brings_its_own_texture() {
        let (schema, root) =
            textured_mapping(&["x.GLB", "y.3DO"], &["x.dds"], &[(0, 0, 1), (-1, 0, 1)]);
        let path = |record| item_model_assets(record, &schema, &root);
        assert_eq!(path(0).unwrap(), (r"Item\GLB\x.GLB".to_owned(), None, None));
        assert!(path(1).unwrap_err().contains("no mesh for model 1"));
        assert!(path(9).unwrap_err().contains("no mesh for model 9")); // out of range
    }

    #[test]
    fn a_record_draws_its_mesh_with_its_own_texture_from_item_dds() {
        // Entries (mesh, texture): one mesh drawn with two textures, a negative and an out-of-range texture.
        let (schema, root) = textured_mapping(
            &["01071.3DO"],
            &["01071.dds", "01071_b.dds"],
            &[(0, 1, 0), (0, 0, 0), (0, -1, 0), (0, 7, 0)],
        );
        let texture = |record| item_model_texture_path(record, &schema, &root).unwrap();
        assert_eq!(texture(0).as_deref(), Some("Item\\DDS\\01071_b.dds"));
        assert_eq!(texture(1).as_deref(), Some("Item\\DDS\\01071.dds"));
        assert_eq!(texture(2), None);
        assert_eq!(texture(3), None);
        assert_eq!(texture(4), None); // past the entries
        // A table that keeps no texture names: none.
        let (schema, root) = mapping(&["a.3DO"], &[0]);
        assert_eq!(item_model_texture_path(0, &schema, &root).unwrap(), None);
    }

    #[test]
    fn a_record_carries_its_alpha_byte() {
        let (schema, root) = textured_mapping(
            &["a.3DO"],
            &[],
            &[(0, -1, 0), (0, -1, 1), (0, -1, 2), (0, -1, 255)],
        );
        let alpha = |record| item_model_alpha(record, &schema, &root).unwrap();
        assert_eq!(
            [alpha(0), alpha(1), alpha(2), alpha(3)],
            [Some(0), Some(1), Some(2), Some(255)]
        );
        assert_eq!(alpha(4), None); // past the entries
        let (schema, root) = textured_mapping(&["a.3DO"], &[], &[(0, -1, 256)]);
        assert!(item_model_alpha(0, &schema, &root).is_err()); // not a byte
    }

    #[test]
    fn a_layout_without_the_alpha_byte_still_opens_the_model_with_no_record_alpha() {
        let (mut schema, root) = textured_mapping(&["a.3DO"], &["a.dds"], &[(0, 0, 1)]);
        let (mesh, texture, alpha) = item_model_assets(0, &schema, &root).unwrap();
        assert_eq!(mesh, "Item\\3DO\\a.3DO");
        assert_eq!(
            (texture.as_deref(), alpha),
            (Some("Item\\DDS\\a.dds"), Some(1))
        );
        schema.objects[2].fields[2].name = "unused".to_owned(); // a layout that lacks `alpha`
        assert!(item_model_alpha(0, &schema, &root).is_err());
        let (mesh, _, alpha) = item_model_assets(0, &schema, &root).unwrap();
        assert_eq!((mesh.as_str(), alpha), ("Item\\3DO\\a.3DO", None));
    }
}
