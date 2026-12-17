//! An old client's cloak lists as documents of the grid, and back into the file they came from, each
//! read as the client reads it: a cloak profile (`cloak\Character\<race>\*.pc`), a cloth texture list
//! (`cloak\ClothTexture\CLOTH_TEXTHRE_<race>.CTL`, 24 names in Episodes 4 to 6 and 28 in Episode 8) and an emblem list
//! (`cloak\Emblem\*.dat`). Their names sit in records of a fixed size, most with what an older tool left after the
//! name's end: a name that changes keeps those bytes, and every byte the client does not read stays where it is.

use super::mon_file::tables;
use super::rules::FieldKind::{CodePageText, Fixed, Locked, Variable};
use super::rules::{FieldRule, Identity, RootRules, RowRule, f, name_at};
use super::{TableDocument, labels};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::sdata::fields::{
    bytes_of, cut, int_of, new_row, object_of, set, set_bytes, set_int, tables_of,
};

/// A profile's records and their limit.
const MESH_RECORD: usize = 0x84;
const CAPE_RECORD: usize = 0x20C;
const MESH_NAME: usize = 0x80;
const MAX_RECORDS: u32 = 4096;
/// A `.CTL` name's record and an emblem's.
const TEXTURE_NAME: usize = 0x100;
const EMBLEM_NAME: usize = 0x104;
/// A cape's numbers by their place in its record: +0x00 its mesh, +0x04 its texture, +0x0C its static mesh,
/// the rest the cloth's.
const CAPE_NUMBERS: [&str; 10] = [
    "mesh",
    "texture",
    "mass_mode",
    "static_mesh",
    "columns",
    "rows",
    "attach_column",
    "attach_row",
    "attach_column_span",
    "attach_row_span",
];
const CAPE_REST: usize = CAPE_RECORD - 4 * CAPE_NUMBERS.len();

/// The table a cloak list's file opens as, by its extension. An emblem list's `.dat` is told by its folder too
/// ([`super::raw_file::schema_of_path`]).
pub(super) fn schema_of(extension: &str) -> Option<[u8; 4]> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "pc" => *b"CPRO",
        "ctl" => *b"CTEX",
        _ => return None,
    })
}

/// `bytes` as the root of a `schema_id` table. Refused: a file the client refuses.
pub(super) fn root_of(schema_id: [u8; 4], bytes: &[u8], schema: &Schema) -> Result<Table> {
    match &schema_id {
        b"CPRO" => Profile::parse(bytes)?.root(schema),
        b"CTEX" => names_root(schema, "ClothTextureList", None, &textures(bytes).names),
        _ => {
            let list = emblems(bytes)?;
            names_root(schema, "EmblemList", list.count, &list.names)
        }
    }
}

/// The form `bytes` are in, in words. Refused as [`root_of`] refuses them.
pub(super) fn form_of(schema_id: [u8; 4], bytes: &[u8]) -> Result<String> {
    Ok(match &schema_id {
        b"CPRO" => {
            let p = Profile::parse(bytes)?;
            format!(
                "Cloak profile · {} meshes, {} capes, {} static meshes",
                p.base.len(),
                p.capes.len(),
                p.cloth.len()
            )
        }
        b"CTEX" => format!("Cloth texture list · {} names", textures(bytes).names.len()),
        _ => {
            let list = emblems(bytes)?;
            let count = list.count.unwrap_or_default();
            format!("Emblem list · count {count} · {} names", list.names.len())
        }
    })
}

/// The file again with `doc`'s values; `original`, the file as it was opened, gives every byte the grid does not show.
/// Refused: a value the client refuses or would read as another.
pub(super) fn write(doc: &TableDocument, original: &[u8]) -> Result<Vec<u8>> {
    let (schema, root, id) = (&*doc.schema, &doc.root, doc.schema_id);
    let out = match &id {
        b"CPRO" => Profile::parse(original)?.update(schema, root)?.write(),
        b"CTEX" => {
            let rows = tables_of(schema, root, "names")?;
            write_names(original, textures(original), rows, schema)?
        }
        _ => {
            let rows = tables_of(schema, root, "names")?;
            write_names(original, emblems(original)?, rows, schema)?
        }
    };
    // Read again as the client reads it: every name it reads is the grid's.
    let again = root_of(id, &out, schema)?;
    let lists: &[(&str, &str)] = match &id {
        b"CPRO" => &[
            ("base_meshes", "asset_name"),
            ("cloth_meshes", "asset_name"),
        ],
        _ => &[("names", "bytes")],
    };
    for (list, field) in lists {
        let names = |root: &Table| -> Result<Vec<Vec<u8>>> {
            (tables_of(schema, root, list)?.iter())
                .map(|r| bytes_of(schema, r, field))
                .collect()
        };
        if names(&again)? != names(root)? {
            return Err(FormatError::invalid(format!(
                "{list}: written, the file would not read back as the table holds it: nothing was saved"
            )));
        }
    }
    Ok(out)
}

/// The client's words for a file it refuses, where, and where it refuses.
fn refused(words: &str, at: &str, _lines: &str) -> FormatError {
    FormatError::invalid(format!("{at}: \"{words}\": the game refuses the file"))
}

/// A record of `size` bytes holding `name` (at most `size` bytes, no NUL): `base` (the record at its place, if any)
/// when it reads the same, else the name, its end when it is shorter than the record, and what `base` had after that.
fn patched(base: &[u8], name: &[u8], size: usize) -> Vec<u8> {
    let mut record = base.to_vec();
    record.resize(size, 0);
    if cut(&record) != name {
        record[..name.len()].copy_from_slice(name);
        if let Some(end) = record.get_mut(name.len()) {
            *end = 0;
        }
    }
    record
}

/// A name the grid holds, refused when it holds a NUL (the game's name ends there) or `size` bytes are too few.
fn fits(name: &[u8], size: usize, at: &str) -> Result<()> {
    if name.contains(&0) {
        return Err(FormatError::invalid(format!(
            "{at}: it holds a NUL, where the game's name ends"
        )));
    }
    if name.len() > size {
        return Err(FormatError::invalid(format!(
            "{at}: it is {} bytes, and its record holds {size}",
            name.len()
        )));
    }
    Ok(())
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

// ---- the profile (.pc) --------------------------------------------------------------------------------------------

/// A mesh of a profile: its identifier and its name's record, as stored.
struct Mesh {
    identifier: u32,
    name: Vec<u8>,
}

/// A cloak profile: its meshes, capes (control records) and static meshes, and the bytes the client ignores after them.
struct Profile {
    base: Vec<Mesh>,
    capes: Vec<Vec<u8>>,
    cloth: Vec<Mesh>,
    rest: Vec<u8>,
}

/// The client's `CloakReader`.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Result<u32> {
        let value = u32_at(self.bytes, self.at)
            .ok_or_else(|| refused("Cloak profile is truncated", "the file", "81-92"))?;
        self.at += 4;
        Ok(value)
    }

    fn count(&mut self, size: usize, list: &str) -> Result<usize> {
        let count = self.u32()?;
        let left = (self.bytes.len() - self.at) as u64;
        if count > MAX_RECORDS || u64::from(count) * size as u64 > left {
            let words = "Cloak profile section count exceeds its authenticated entry";
            return Err(refused(words, &format!("{list}: {count}"), "29-38"));
        }
        Ok(count as usize)
    }

    fn take(&mut self, n: usize) -> &[u8] {
        let taken = &self.bytes[self.at..self.at + n];
        self.at += n;
        taken
    }

    fn meshes(&mut self, list: &str) -> Result<Vec<Mesh>> {
        let mut out = Vec::new();
        for i in 0..self.count(MESH_RECORD, list)? {
            let identifier = self.u32()?;
            let name = self.take(MESH_NAME).to_vec();
            mesh_name(&name).map_err(|words| refused(words, &format!("{list} {i}"), "40-70"))?;
            out.push(Mesh { identifier, name });
        }
        Ok(out)
    }
}

/// The mesh name a record holds, as the client reads it, or its words for one it refuses.
fn mesh_name(record: &[u8]) -> std::result::Result<&[u8], &'static str> {
    let end =
        (record.iter().position(|&c| c == 0)).ok_or("Cloak profile mesh name is not terminated")?;
    let name = &record[..end];
    if name.is_empty() {
        return Err("Cloak profile mesh name is empty");
    }
    if name
        .iter()
        .any(|&c| !(0x20..=0x7e).contains(&c) || c == b':' || c == b'\\')
    {
        return Err("Cloak profile mesh name is not a safe archive-relative name");
    }
    Ok(name)
}

impl Profile {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut r = Reader { bytes, at: 0 };
        let base = r.meshes("base_meshes")?;
        let capes = (0..r.count(CAPE_RECORD, "capes")?)
            .map(|_| r.take(CAPE_RECORD).to_vec())
            .collect();
        let cloth = r.meshes("cloth_meshes")?;
        // Trailing bytes are ignored.
        let rest = bytes[r.at..].to_vec();
        Ok(Self {
            base,
            capes,
            cloth,
            rest,
        })
    }

    fn root(&self, schema: &Schema) -> Result<Table> {
        let mesh = object_of(schema, "ClothMeshRef")?;
        let meshes = |list: &[Mesh]| -> Result<Vec<Table>> {
            let one = |m: &Mesh| {
                let mut row = new_row(schema, mesh)?;
                set_int(schema, &mut row, "identifier", m.identifier.into())?;
                set_bytes(schema, &mut row, "asset_name", cut(&m.name))?;
                Ok(row)
            };
            list.iter().map(one).collect()
        };
        let cape = object_of(schema, "ClothCape")?;
        let mut capes = Vec::with_capacity(self.capes.len());
        for record in &self.capes {
            let mut row = new_row(schema, cape)?;
            for (i, field) in CAPE_NUMBERS.iter().enumerate() {
                let value = u32_at(record, 4 * i).unwrap_or_default();
                set_int(schema, &mut row, field, value.into())?;
            }
            set_bytes(schema, &mut row, "rest", &record[4 * CAPE_NUMBERS.len()..])?;
            capes.push(row);
        }
        let mut root = new_row(schema, object_of(schema, "ClothProfile")?)?;
        set(
            schema,
            &mut root,
            "base_meshes",
            tables(meshes(&self.base)?),
        )?;
        set(schema, &mut root, "capes", tables(capes))?;
        set(
            schema,
            &mut root,
            "cloth_meshes",
            tables(meshes(&self.cloth)?),
        )?;
        Ok(root)
    }

    fn update(self, schema: &Schema, root: &Table) -> Result<Self> {
        let base = update_meshes(schema, root, "base_meshes", &self.base)?;
        let cloth = update_meshes(schema, root, "cloth_meshes", &self.cloth)?;
        let mut capes = Vec::new();
        for (i, row) in tables_of(schema, root, "capes")?.iter().enumerate() {
            let mut record = Vec::with_capacity(CAPE_RECORD);
            for field in CAPE_NUMBERS {
                record.extend((int_of(schema, row, field)? as u32).to_le_bytes());
            }
            let rest = bytes_of(schema, row, "rest")?;
            if rest.len() != CAPE_REST {
                return Err(FormatError::invalid(format!(
                    "capes {i}: its other bytes are {}, and a cape's record holds {CAPE_REST} after its numbers",
                    rest.len()
                )));
            }
            record.extend(rest);
            capes.push(record);
        }
        Ok(Self {
            base,
            capes,
            cloth,
            ..self
        })
    }

    fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let meshes = |out: &mut Vec<u8>, list: &[Mesh]| {
            out.extend((list.len() as u32).to_le_bytes());
            for m in list {
                out.extend(m.identifier.to_le_bytes());
                out.extend(&m.name);
            }
        };
        meshes(&mut out, &self.base);
        out.extend((self.capes.len() as u32).to_le_bytes());
        self.capes.iter().for_each(|c| out.extend(c));
        meshes(&mut out, &self.cloth);
        out.extend(&self.rest);
        out
    }
}

/// The meshes of `list` with the grid's values. A row from the file keeps its record's bytes after the name; a new one
/// copied from a row of the file starts from that row's. A name is refused in the client's words.
fn update_meshes(schema: &Schema, root: &Table, list: &str, was: &[Mesh]) -> Result<Vec<Mesh>> {
    let mut out = Vec::new();
    for (i, row) in tables_of(schema, root, list)?.iter().enumerate() {
        let at = format!("{list} {i}");
        let known = was.get(i).filter(|_| row.origin.is_some());
        let base = known.or_else(|| row.made_from.and_then(|from| was.get(from)));
        let name = bytes_of(schema, row, "asset_name")?;
        // The client needs the name's end in its record.
        if name.len() >= MESH_NAME {
            return Err(refused(
                "Cloak profile mesh name is not terminated",
                &at,
                "40-70",
            ));
        }
        fits(&name, MESH_NAME, &at)?;
        let record = patched(base.map_or(&[][..], |m| &m.name), &name, MESH_NAME);
        mesh_name(&record).map_err(|words| refused(words, &at, "40-70"))?;
        out.push(Mesh {
            identifier: int_of(schema, row, "identifier")? as u32,
            name: record,
        });
    }
    Ok(out)
}

// ---- the texture (.CTL) and emblem (.dat) lists -------------------------------------------------------------------

/// A list of names in records of one size after a 4-byte count, as read: the count (`None`: the file is shorter than
/// it), the names the client reads, and their records' size.
struct Names<'a> {
    count: Option<i32>,
    names: Vec<&'a [u8]>,
    size: usize,
}

/// The names of the records up to the count, while whole records remain, each up to its first NUL or its record's end.
fn read_names(bytes: &[u8], size: usize) -> Names<'_> {
    let Some(count) = u32_at(bytes, 0).map(|c| c as i32) else {
        return Names {
            count: None,
            names: Vec::new(),
            size,
        };
    };
    let whole = (bytes.len() - 4) / size;
    let read = usize::try_from(count).map_or(0, |c| c.min(whole));
    let names = (0..read)
        .map(|i| cut(&bytes[4 + i * size..4 + (i + 1) * size]))
        .collect();
    Names {
        count: Some(count),
        names,
        size,
    }
}

/// A `.CTL` as `DecodeCloakTextureList` reads it: it refuses none, and reads a file shorter than its count as no names.
fn textures(bytes: &[u8]) -> Names<'_> {
    read_names(bytes, TEXTURE_NAME)
}

/// An emblem list as `DecodeCloakEmblemList` reads it. Refused: a file the loader fails on.
fn emblems(bytes: &[u8]) -> Result<Names<'_>> {
    let list = read_names(bytes, EMBLEM_NAME);
    match list.count {
        None => Err(FormatError::invalid(
            "the file is shorter than its 4-byte count: the game reads no emblem list from it",
        )),
        Some(count) if count <= 0 => Err(FormatError::invalid(format!(
            "its count is {count}: the game fails to load an emblem list whose count is not above 0 \
"
        ))),
        Some(_) => Ok(list),
    }
}

fn names_root(schema: &Schema, object: &str, count: Option<i32>, names: &[&[u8]]) -> Result<Table> {
    let name = object_of(schema, "Name")?;
    let one = |n: &&[u8]| {
        let mut row = new_row(schema, name)?;
        set_bytes(schema, &mut row, "bytes", n)?;
        Ok(row)
    };
    let rows = names.iter().map(one).collect::<Result<_>>()?;
    let mut root = new_row(schema, object_of(schema, object)?)?;
    if let Some(count) = count {
        set_int(schema, &mut root, "count", u64::from(count as u32))?;
    }
    set(schema, &mut root, "names", tables(rows))?;
    Ok(root)
}

/// `original` with the names of `rows`, each in the record at its place: a new row in the bytes the file has there, if
/// any. The count is the file's while the number of names is, else that number; the bytes after the last record
/// written stay.
fn write_names(
    original: &[u8],
    was: Names<'_>,
    rows: &[Table],
    schema: &Schema,
) -> Result<Vec<u8>> {
    let count = match was.count {
        Some(count) if rows.len() == was.names.len() => count,
        None if rows.is_empty() => return Ok(original.to_vec()),
        None => {
            return Err(FormatError::invalid(
                "the file is shorter than its 4-byte count, so the game reads no names from it: names are added to a \
                 whole list only",
            ));
        }
        Some(_) => i32::try_from(rows.len())
            .map_err(|_| FormatError::invalid("more names than a count holds"))?,
    };
    let (records, size) = (&original[4..], was.size);
    let mut out = count.to_le_bytes().to_vec();
    for (i, row) in rows.iter().enumerate() {
        let name = bytes_of(schema, row, "bytes")?;
        fits(&name, size, &format!("names {i}"))?;
        let base = records.get(i * size..(i + 1) * size).unwrap_or_default();
        out.extend(patched(base, &name, size));
    }
    out.extend(records.get(rows.len() * size..).unwrap_or_default());
    Ok(out)
}

// ---- the rules ----------------------------------------------------------------------------------------------------

const fn rows(
    field: &'static str,
    referenced_by: &'static str,
    label: Option<labels::LabelRule>,
) -> RowRule {
    RowRule {
        field,
        identity: Identity::Position,
        referenced_by,
        inner: None,
        label,
        names: None,
    }
}

const NAME: FieldRule = f(
    "Name",
    "bytes",
    CodePageText,
    "a file name: its record holds it, its end and what follows",
);

/// What the grid may change in a cloak list read from its own file. Only such a table takes them ([`rules_of`]):
/// The studio's own cloak tables stay as they were.
const LIST_ROOTS: &[RootRules] = &[
    RootRules {
        schema_id: "CPRO",
        rows: &[
            rows(
                "capes",
                "a character's cape type (its row) and the race's .CTL (its texture)",
                None,
            ),
            rows(
                "base_meshes",
                "the mesh column of the capes",
                name_at(&["asset_name"]),
            ),
            rows(
                "cloth_meshes",
                "the static mesh column of the capes",
                name_at(&["asset_name"]),
            ),
        ],
        fields: &[
            f(
                "ClothProfile",
                "controls",
                Locked,
                "the capes below hold these records, one row each",
            ),
            f("ClothProfile", "base_meshes", Variable, ""),
            f("ClothProfile", "capes", Variable, ""),
            f("ClothProfile", "cloth_meshes", Variable, ""),
            f(
                "ClothMeshRef",
                "asset_name",
                CodePageText,
                "a mesh file name of 1 to 127 letters, digits and signs, without : or \\",
            ),
            f(
                "ClothCape",
                "mesh",
                Variable,
                "a row of the meshes; outside them the cape is not drawn",
            ),
            f(
                "ClothCape",
                "texture",
                Variable,
                "a row of the race's CLOTH_TEXTHRE_<race>.CTL",
            ),
            f(
                "ClothCape",
                "static_mesh",
                Variable,
                "a row of the static meshes; -1 for none",
            ),
            f(
                "ClothCape",
                "rest",
                Fixed(CAPE_REST),
                "the record's bytes after its numbers, which the cloth reads by place and the studio does not name",
            ),
        ],
        refs: &[],
        recipes: &[],
        notes: &[
            "A cape's row number is the cape the game picks: rows are added at the end. Its numbers are the first 40 \
             bytes of its 524-byte record.",
        ],
        semantic: None,
    },
    RootRules {
        schema_id: "CTEX",
        rows: &[rows(
            "names",
            "the texture column of the race's capes",
            name_at(&["bytes"]),
        )],
        fields: &[f("ClothTextureList", "names", Variable, ""), NAME],
        refs: &[],
        recipes: &[],
        notes: &[
            "A name's row number is the texture a cape names: rows are added at the end. A name is at most 256 bytes.",
        ],
        semantic: None,
    },
    RootRules {
        schema_id: "EMBL",
        rows: &[rows(
            "names",
            "a guild's emblem number",
            name_at(&["bytes"]),
        )],
        fields: &[
            f(
                "EmblemList",
                "count",
                Locked,
                "the file's count as written; a name added or removed writes the number of names",
            ),
            f("EmblemList", "names", Variable, ""),
            NAME,
        ],
        refs: &[],
        recipes: &[],
        notes: &[
            "A name's row number is the emblem's: rows are added at the end. A name is at most 260 bytes.",
            "EmblemBack.dat and EmblemFront.dat share one count in game, EmblemFront's: \
             add or remove a name in both.",
        ],
        semantic: None,
    },
];

/// The rules of a cloak list read from its own file (a `.pc`, `.CTL` or `.dat`).
pub fn rules_of(schema_id: &[u8; 4]) -> Option<&'static RootRules> {
    LIST_ROOTS
        .iter()
        .find(|r| r.schema_id.as_bytes() == schema_id)
}

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
