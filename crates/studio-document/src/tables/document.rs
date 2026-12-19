//! A table as a value tree in its schema, and the bytes it is held in between two steps: its kind, its layout's id and
//! the encoded tree.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::error::{FormatError, Result};
use crate::fb::{Limits, Schema, Table, decode_root, encode_root};
use crate::table_kind::{fourcc_text, root_object_name};

/// The layouts in use, by their id.
#[derive(Debug, Default)]
pub struct LayoutStore {
    layouts: Mutex<HashMap<u32, Arc<Schema>>>,
}

impl LayoutStore {
    /// Adds a layout under `layout_id`.
    pub fn insert(&self, layout_id: u32, schema: Schema) {
        if let Ok(mut layouts) = self.layouts.lock() {
            layouts.insert(layout_id, Arc::new(schema));
        }
    }

    /// The layout `layout_id`.
    pub fn get(&self, layout_id: u32) -> Result<Arc<Schema>> {
        (self.layouts.lock().ok())
            .and_then(|l| l.get(&layout_id).cloned())
            .ok_or_else(|| FormatError::invalid(format!("no table layout {layout_id:08X}")))
    }
}

/// A table in its layout.
#[derive(Debug, Clone)]
pub struct TableDocument {
    /// The kind of table (`ITEM`, `SKIL`, …).
    pub schema_id: [u8; 4],
    pub layout_id: u32,
    pub schema: Arc<Schema>,
    /// Index of the root object in `schema`.
    pub root_object: usize,
    pub root: Table,
}

fn root_of(schema: &Schema, schema_id: [u8; 4], layout_id: u32) -> Result<usize> {
    let name = root_object_name(&schema_id).ok_or_else(|| {
        FormatError::Unsupported(format!("table kind {}", fourcc_text(&schema_id)))
    })?;
    schema
        .object_index(name)
        .ok_or_else(|| FormatError::invalid(format!("layout {layout_id:08X} has no {name}")))
}

impl TableDocument {
    /// Whether the rows of both are of one table in one layout, so that they can be compared.
    pub fn compares_with(&self, other: &Self) -> bool {
        self.schema_id == other.schema_id
            && self.root_object == other.root_object
            && (self.schema.objects == other.schema.objects
                || self.layout_id == other.layout_id
                    && self.schema.differs_in_columns(&other.schema))
    }

    /// Reads what [`Self::encode`] gives, with every check of the tree.
    pub fn decode(bytes: &[u8], layouts: &LayoutStore) -> Result<Self> {
        let short = || FormatError::invalid("the table is cut short");
        let (schema_id, rest) = bytes.split_first_chunk::<4>().ok_or_else(short)?;
        let (layout, body) = rest.split_first_chunk::<4>().ok_or_else(short)?;
        let layout_id = u32::from_le_bytes(*layout);
        let schema = layouts.get(layout_id)?;
        let root_object = root_of(&schema, *schema_id, layout_id)?;
        let root = decode_root(&schema, root_object, body, Limits::default())?;
        Ok(Self {
            schema_id: *schema_id,
            layout_id,
            schema,
            root_object,
            root,
        })
    }

    /// A document for `schema_id` in layout `layout_id` with the given root.
    pub fn from_root(
        schema_id: [u8; 4],
        layout_id: u32,
        layouts: &LayoutStore,
        root: Table,
    ) -> Result<Self> {
        let schema = layouts.get(layout_id)?;
        let root_object = root_of(&schema, schema_id, layout_id)?;
        if root.object != root_object {
            return Err(FormatError::invalid(
                "the root table is not the kind's root",
            ));
        }
        Ok(Self {
            schema_id,
            layout_id,
            schema,
            root_object,
            root,
        })
    }

    /// A document in a schema made in code, in no layout.
    pub fn in_memory(schema_id: [u8; 4], schema: Schema, root: Table) -> Self {
        Self {
            schema_id,
            layout_id: 0,
            schema: Arc::new(schema),
            root_object: root.object,
            root,
        }
    }

    /// The table's bytes: kind, layout and the tree in its source's object order.
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.encode_with(&[])
    }

    /// Like [`TableDocument::encode`], creating new objects in the order `recipes` name.
    pub fn encode_with(&self, recipes: crate::fb::Recipes<'_>) -> Result<Vec<u8>> {
        let body = encode_root(&self.schema, &self.root, recipes)?;
        Ok([&self.schema_id[..], &self.layout_id.to_le_bytes(), &body].concat())
    }

    /// Encodes (with `recipes`), decodes the result again and checks it holds exactly this document's values.
    pub fn encode_verified_with(
        &self,
        layouts: &LayoutStore,
        recipes: crate::fb::Recipes<'_>,
    ) -> Result<Vec<u8>> {
        Ok(self.encode_read_again(layouts, recipes)?.0)
    }

    /// [`Self::encode_verified_with`], and the document read from the bytes: a caller that reads them next takes it
    /// rather than decoding them twice.
    pub fn encode_read_again(
        &self,
        layouts: &LayoutStore,
        recipes: crate::fb::Recipes<'_>,
    ) -> Result<(Vec<u8>, Self)> {
        let bytes = self.encode_with(recipes)?;
        let again = Self::decode(&bytes, layouts)?;
        if again.root != self.root {
            return Err(FormatError::Integrity(
                "the encoded table does not decode to the edited values".to_owned(),
            ));
        }
        Ok((bytes, again))
    }

    /// [`Self::encode_verified_with`], without recipes.
    pub fn encode_verified(&self, layouts: &LayoutStore) -> Result<Vec<u8>> {
        self.encode_verified_with(layouts, &[])
    }

    pub fn root_name(&self) -> &str {
        self.schema
            .objects
            .get(self.root_object)
            .map_or("", |o| o.short_name())
    }
}
