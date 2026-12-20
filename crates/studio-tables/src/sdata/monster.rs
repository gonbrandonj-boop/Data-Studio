//! `Monster\Monster.SData`: a record count (its low word is used),
//! then per monster a dword-length name and 31 record bytes. A monster's id is its row. Episode 8's client ships
//! 36-byte records: the 31, then its colour.

use super::fields::{
    Slot, copy, cut, encode_lossy, fill, get, int, live_slots, new_row, object_of, put_text, set,
    store, stored_text, tables_of,
};
#[cfg(test)]
use super::fields::{int_of, set_int};
use super::item::{SOURCE_OR_BASE, not_in_sdata, only_in_table, sample};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::text::CodePage;

pub const TAIL: usize = 31;
/// Episode 8's colour after the 31 bytes: colortype, colorhue (a word), colorsaturation, colorlight.
pub const COLOUR: usize = 5;
/// A new monster's colour in a 36-byte file: what the client draws a monster without one with,
/// the built-in layout's defaults.
pub(super) const NEW_COLOUR: [u8; COLOUR] = [1, 0, 0, 50, 0];
pub(crate) const COLOUR_SLOTS: &[(&str, Slot)] = &[
    ("colortype", int(0, 1)),
    ("colorhue", int(1, 2)),
    ("colorsaturation", int(3, 1)),
    ("colorlight", int(4, 1)),
];

/// The fields `DecodeMonsterDefinitions` reads from the 31 record bytes. The others are [`SERVER_SLOTS`].
pub(crate) const SLOTS: &[(&str, Slot)] = &[
    ("model", int(0, 2)),
    ("level", int(2, 2)),
    ("source_size", int(9, 1)),
    ("movement_speed", int(10, 1)),
    ("element", int(11, 1)),
    ("walk_milliseconds", int(12, 4)),
    ("walk_distance", int(16, 1)),
    ("run_milliseconds", int(17, 4)),
    ("run_distance", int(21, 1)),
    ("attack_kinds", int(23, 1)),
    ("second_attack_kinds", int(25, 1)),
    ("third_attack_kinds", int(27, 1)),
];

/// The rest of the 31 bytes: the old server's numbers, which the studio's own table does not keep and the built-in
/// layout shows (`legacy_layout.rs`). Named as Episode 8's columns; an attack type is a
/// skill id's low byte there.
pub(crate) const SERVER_SLOTS: &[(&str, Slot)] = &[
    ("ai", int(4, 1)),
    ("hp", int(5, 4)),
    ("attacktype1", int(22, 1)),
    ("attacktype2", int(24, 1)),
    ("attacktype3", int(26, 1)),
    ("attackplus3", int(28, 1)),
    ("questitem", int(29, 2)),
];

/// The monster fields Monster.SData does not give `DecodeMonsterDefinitions` (the nameplate's classification and
/// FunctionalPetSize.xml's values).
pub const NOT_IN_SDATA: &[&str] = &[
    "classification",
    "functional_pet",
    "dyeing_size",
    "point_shop_size",
    "particle_effect_size",
    "effect_height_3d",
    "effect_size_3d",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonsterRecord {
    /// The name as stored.
    pub name: Vec<u8>,
    pub tail: [u8; TAIL],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonsterFile {
    pub monsters: Vec<MonsterRecord>,
    /// Each monster's colour when the records are 36 bytes (Episode 8's), else empty.
    pub colours: Vec<[u8; COLOUR]>,
}

impl MonsterFile {
    /// Reads a plain body: 31-byte records when they end at the body's end, else 36-byte ones when those do, else 31-byte
    /// ones with the bytes after them ignored, else 36-byte ones with them ignored.
    /// Refused when the count or a record runs past the data.
    pub fn parse(plain: &[u8]) -> Result<Self> {
        let narrow = Self::parse_as(plain, 0);
        if let Ok((file, true)) = narrow {
            return Ok(file);
        }
        let wide = Self::parse_as(plain, COLOUR);
        if let Ok((file, true)) = wide {
            return Ok(file);
        }
        match (narrow, wide) {
            (Err(_), Ok((file, _))) => Ok(file),
            (narrow, _) => narrow.map(|(file, _)| file),
        }
    }

    /// The records with `extra` colour bytes after the 31, and whether they end at the body's end.
    fn parse_as(plain: &[u8], extra: usize) -> Result<(Self, bool)> {
        let mut r = ByteReader::new(plain, "Monster.SData");
        let n = r.u32()? & 0xFFFF;
        if u64::from(n) * (4 + TAIL + extra) as u64 > r.remaining() as u64 {
            return Err(FormatError::invalid(
                "Monster.SData record count exceeds its data",
            ));
        }
        let mut monsters = Vec::with_capacity(n as usize);
        let mut colours = Vec::new();
        for _ in 0..n {
            let label = r.u32()? as usize;
            if r.remaining() < label + TAIL + extra {
                return Err(FormatError::invalid("Truncated Monster.SData record"));
            }
            let name = r.take(label)?.to_vec();
            let tail = r.array::<TAIL>()?;
            monsters.push(MonsterRecord { name, tail });
            if extra > 0 {
                colours.push(r.array::<COLOUR>()?);
            }
        }
        Ok((Self { monsters, colours }, r.is_at_end()))
    }

    /// The body: every record 36 bytes when any has a colour (one with none gets [`NEW_COLOUR`]),
    /// else 31.
    pub fn write(&self) -> Vec<u8> {
        let mut out = (self.monsters.len() as u32).to_le_bytes().to_vec();
        let wide = !self.colours.is_empty();
        for (i, m) in self.monsters.iter().enumerate() {
            put_text(&mut out, &m.name);
            out.extend_from_slice(&m.tail);
            if wide {
                out.extend_from_slice(self.colours.get(i).unwrap_or(&NEW_COLOUR));
            }
        }
        out
    }

    /// The same monsters in the width a change of format's target chooses, not the file's: 36 bytes
    /// when `wide`, each colour kept, else [`NEW_COLOUR`]; 31 when not, with no colour.
    pub(super) fn with_width(&self, wide: bool) -> Self {
        let colour = |i: usize| self.colours.get(i).copied().unwrap_or(NEW_COLOUR);
        Self {
            monsters: self.monsters.clone(),
            colours: match wide {
                true => (0..self.monsters.len()).map(colour).collect(),
                false => Vec::new(),
            },
        }
    }
}

/// The name as `DecodeMonsterDefinitions` gives it: cut at the first NUL, read in `page` (the client's code page), a
/// control character as `?`.
pub(super) fn display(page: CodePage, stored: &[u8]) -> String {
    page.decode_lossy(cut(stored))
        .chars()
        .map(|c| {
            if (c as u32) < 32 || c as u32 == 127 {
                '?'
            } else {
                c
            }
        })
        .collect()
}

/// The `MonsterTable` of `file`. With `base` (a monster table), the fields Monster.SData lacks come from
/// its row at the same position.
pub(crate) fn to_doc(
    file: &MonsterFile,
    schema: &Schema,
    base: Option<(&Schema, &Table)>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Table> {
    let monster = object_of(schema, "Monster")?;
    let colour = live_slots(schema, monster, COLOUR_SLOTS)?;
    let servers = live_slots(schema, monster, SERVER_SLOTS)?;
    let base_rows = match base {
        Some((s, root)) => tables_of(s, root, "monsters")?,
        None => &[],
    };
    let mut rows = Vec::with_capacity(file.monsters.len());
    for (i, m) in file.monsters.iter().enumerate() {
        let mut row = new_row(schema, monster)?;
        set(
            schema,
            &mut row,
            "display_name",
            Value::String(display(page, &m.name).into_bytes()),
        )?;
        fill(schema, &mut row, &m.tail, SLOTS)?;
        fill(schema, &mut row, &m.tail, &servers)?;
        if let Some(c) = file.colours.get(i) {
            fill(schema, &mut row, c, &colour)?;
        }
        if let (Some((base_schema, _)), Some(b)) = (base, base_rows.get(i)) {
            copy(base_schema, b, schema, &mut row, NOT_IN_SDATA)?;
        }
        rows.push(row);
    }
    let from_base = base_rows.len().min(rows.len());
    not_in_sdata(
        notes,
        "monster",
        NOT_IN_SDATA,
        base.is_some(),
        from_base,
        rows.len(),
    );
    let mut root = new_row(schema, object_of(schema, "MonsterTable")?)?;
    set(
        schema,
        &mut root,
        "monsters",
        Value::Vector(Vector::Tables(rows)),
    )?;
    Ok(root)
}

/// Monster.SData for the table document `root`, a monster per row. The bytes a game's layout has no field for
/// ([`SERVER_SLOTS`]) come from `base` (a parsed Monster.SData) at the same row, else are 0; a name the base reads the same keeps the
/// base's stored bytes. A base of 36-byte records gives 36-byte records, each colour from its row's colour fields (a
/// layout without them: the base's at the same row, else [`NEW_COLOUR`]); any other gives 31-byte ones.
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&MonsterFile>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<MonsterFile> {
    let rows = tables_of(schema, root, "monsters")?;
    let wide = base.is_some_and(|b| !b.colours.is_empty());
    let slots = |of| match rows.first() {
        Some(row) => live_slots(schema, row.object, of),
        None => Ok(Vec::new()),
    };
    let (colour, servers) = (slots(COLOUR_SLOTS)?, slots(SERVER_SLOTS)?);
    let mut colours = Vec::new();
    let mut monsters = Vec::with_capacity(rows.len());
    let (mut lossy, mut other) = (Vec::new(), Vec::new());
    for (i, row) in rows.iter().enumerate() {
        let previous = base.and_then(|b| b.monsters.get(i));
        let mut tail = previous.map_or([0; TAIL], |p| p.tail);
        store(schema, row, &mut tail, SLOTS)?;
        store(schema, row, &mut tail, &servers)?;
        // The model and the level; a table that holds the HP itself takes none from another row.
        if servers.is_empty() && previous.is_some_and(|p| p.tail[..4] != tail[..4]) {
            other.push(i.to_string());
        }
        let name = match get(schema, row, "display_name")? {
            Some(Value::String(b)) => String::from_utf8_lossy(b).into_owned(),
            _ => String::new(),
        };
        let stored = match previous {
            Some(p) if display(page, &p.name) == name => p.name.clone(),
            _ => {
                let (bytes, replaced) = encode_lossy(page, &name);
                if replaced {
                    lossy.push(i.to_string());
                }
                stored_text(&bytes, None, cut)
            }
        };
        monsters.push(MonsterRecord { name: stored, tail });
        if wide {
            let mut c = base
                .and_then(|b| b.colours.get(i))
                .copied()
                .unwrap_or(NEW_COLOUR);
            store(schema, row, &mut c, &colour)?;
            colours.push(c);
        }
    }
    only_in_table(notes, schema, "monsters", NOT_IN_SDATA, rows)?;
    // Episode 8's own file keeps the colour in its columns.
    if !wide && schema.columns.is_empty() {
        let names: Vec<&str> = colour.iter().map(|(name, _)| *name).collect();
        only_in_table(notes, schema, "monsters", &names, rows)?;
    }
    let kept = base.map_or(0, |b| b.monsters.len().min(rows.len()));
    if kept < rows.len() && servers.is_empty() {
        notes.push(format!(
            "{} of {} monsters: the HP and the 7 record bytes the client does not read, which the table does not \
             keep, are 0{}",
            rows.len() - kept,
            rows.len(),
            if base.is_some() { " (the base has no such row)" } else { SOURCE_OR_BASE }
        ));
    }
    if !other.is_empty() {
        notes.push(format!(
            "{} monsters ({}) have another model or level than the row their HP was read from. If rows were added or \
             removed in between, the HP is another monster's",
            other.len(),
            sample(&other)
        ));
    }
    if !lossy.is_empty() {
        notes.push(format!(
            "monsters {}: a name character has no form in the code page and was written as ?",
            sample(&lossy)
        ));
    }
    Ok(MonsterFile { monsters, colours })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::sdata::file::{self, SDataFormat};
    use crate::tables::legacy_layout::{self, LAYOUT};
    use crate::tables::{Session, Step, TableDocument};

    /// Opens `bytes` as the grid does, through the built-in layout.
    fn opened(bytes: &[u8]) -> (TableDocument, SDataFormat) {
        let store = legacy_layout::store().unwrap();
        let page = CodePage::default();
        let (table, format) = file::open("Monster.SData", bytes, LAYOUT, &store, page).unwrap();
        (TableDocument::decode(&table, &store).unwrap(), format)
    }

    /// Saves `doc` over `bytes`, as the grid does.
    fn saved(doc: &TableDocument, bytes: &[u8], format: SDataFormat) -> Result<Vec<u8>> {
        let store = legacy_layout::store().unwrap();
        format.write(doc, bytes, &store, &mut Vec::new())
    }

    fn monsters(doc: &mut TableDocument) -> (std::sync::Arc<Schema>, &mut Vec<Table>) {
        let schema = doc.schema.clone();
        let at = schema
            .object(doc.root.object)
            .unwrap()
            .field_index("monsters")
            .unwrap();
        let Some(Value::Vector(Vector::Tables(rows))) = doc.root.fields[at].as_mut() else {
            panic!("monsters")
        };
        (schema, rows)
    }

    fn colour(schema: &Schema, row: &Table) -> Vec<u64> {
        COLOUR_SLOTS
            .iter()
            .map(|(name, _)| int_of(schema, row, name).unwrap())
            .collect()
    }

    /// A Monster.SData body of two monsters whose records are `width` bytes: the 31 numbered from `first`, then (36)
    /// Episode 8's colour, a hue of 288.
    fn body(width: usize, first: u8) -> Vec<u8> {
        let mut out = 2u32.to_le_bytes().to_vec();
        for (i, name) in [&b"Wolf\0"[..], b"\0"].into_iter().enumerate() {
            put_text(&mut out, name);
            out.extend((0..TAIL as u8).map(|b| first.wrapping_add(b).wrapping_add(i as u8)));
            if width == 36 {
                out.extend_from_slice(&[1, 0x20, 0x01, 50, i as u8]);
            }
        }
        out
    }

    #[test]
    fn a_36_byte_record_keeps_its_31_bytes_and_its_colour() {
        let bytes = body(36, 3);
        let file = MonsterFile::parse(&bytes).unwrap();
        assert_eq!(file.monsters.len(), 2);
        assert_eq!(file.monsters[0].name, b"Wolf\0");
        assert_eq!(file.monsters[1].tail[0], 4);
        assert!(file.write() == bytes);
    }

    /// A file with fewer colours than monsters is written 36 bytes a record throughout, and
    /// a 36-byte file with bytes after its last record reads as one, those bytes left out.
    #[test]
    fn every_record_is_written_one_width_and_a_wide_file_with_trailing_bytes_reads() {
        let mut file = MonsterFile::parse(&body(36, 3)).unwrap();
        file.colours.pop();
        let again = MonsterFile::parse(&file.write()).unwrap();
        assert_eq!(again.monsters, file.monsters);
        assert_eq!(again.colours, [file.colours[0], NEW_COLOUR]);

        let mut more = body(36, 3);
        more.extend_from_slice(&[9; 3]);
        let read = MonsterFile::parse(&more).unwrap();
        assert_eq!(read.write(), body(36, 3));
    }

    #[test]
    fn a_31_byte_record_reads_as_today() {
        let bytes = body(31, 3);
        let file = MonsterFile::parse(&bytes).unwrap();
        assert_eq!(file.monsters[1].tail[30], 34);
        assert!(file.write() == bytes);
        // Bytes after the last record are still ignored.
        let mut more = bytes.clone();
        more.extend_from_slice(&[9; 3]);
        assert!(MonsterFile::parse(&more).unwrap().write() == bytes);
    }

    #[test]
    fn the_colour_shows_as_four_columns_and_a_new_monster_gets_the_drawn_default() {
        let bytes = body(36, 3);
        let (mut doc, format) = opened(&bytes);
        assert!(saved(&doc, &bytes, format).unwrap() == bytes);
        let (schema, rows) = monsters(&mut doc);
        assert_eq!(colour(&schema, &rows[0]), [1, 288, 50, 0]);
        assert_eq!(colour(&schema, &rows[1]), [1, 288, 50, 1]);
        set_int(&schema, &mut rows[1], "colorhue", 7).unwrap();
        rows.push(new_row(&schema, rows[0].object).unwrap());
        let file = MonsterFile::parse(&saved(&doc, &bytes, format).unwrap()).unwrap();
        assert_eq!(
            file.colours,
            [[1, 0x20, 0x01, 50, 0], [1, 7, 0, 50, 1], NEW_COLOUR]
        );
    }

    /// A colour typed in the grid is refused at the cell, in words, in a 31-byte file (which holds none) and a
    /// 36-byte one alike; the other cells still edit.
    #[test]
    fn the_grid_refuses_a_typed_colour_at_the_cell() {
        let store = legacy_layout::store().unwrap();
        let page = CodePage::default();
        let cell = |field: &str| {
            let f = |name: &str| Step::Field(name.to_owned());
            [f("monsters"), Step::Index(0), f(field)]
        };
        for width in [31, 36] {
            let bytes = body(width, 3);
            let (table, _) = file::open("Monster.SData", &bytes, LAYOUT, &store, page).unwrap();
            let mut session = Session::open(&table, &store, page).unwrap();
            for field in ["colortype", "colorhue", "colorsaturation", "colorlight"] {
                let e = session.set(&cell(field), "7").unwrap_err().to_string();
                assert!(e.contains(&format!("{field} is locked")), "{width}: {e}");
            }
            session.set(&cell("level"), "9").unwrap();
        }
    }

    #[test]
    fn a_31_byte_file_keeps_no_colour_and_refuses_one_set() {
        let bytes = body(31, 3);
        let (mut doc, format) = opened(&bytes);
        assert!(saved(&doc, &bytes, format).unwrap() == bytes);
        let (schema, rows) = monsters(&mut doc);
        set_int(&schema, &mut rows[0], "colorhue", 7).unwrap();
        let e = saved(&doc, &bytes, format).unwrap_err().to_string();
        assert!(e.contains("monsters[0] colorhue"), "{e}");
    }

    /// Real (`STUDIO_LEGACY_SAMPLES`): each client's Monster.SData opened as the grid opens it saves unchanged.
    /// Episode 8's 4,774 monsters have 36-byte records and show their colours; the others' show none.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn the_four_clients_monsters_save_byte_for_byte() {
        let Some(files) = crate::sdata::tests::real_files(b"\\monster\\monster.sdata") else {
            return;
        };
        assert_eq!(files.len(), 4);
        for (client, bytes) in &files {
            let (mut doc, format) = opened(bytes);
            assert!(saved(&doc, bytes, format).unwrap() == *bytes, "{client}");
            let (schema, rows) = monsters(&mut doc);
            let hued = rows.iter().filter(|r| colour(&schema, r)[1] != 0).count();
            assert_eq!(hued > 0, *client == "EP8", "{client}");
            if *client == "EP8" {
                assert_eq!(rows.len(), 4774);
            }
        }
    }
}
