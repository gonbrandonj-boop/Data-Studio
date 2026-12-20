//! `Npc\PriestTalk.SData`, the same 50,985 bytes in the four clients. No reader of it is known: the game client has
//! none, and shStudio reads its bytes and opens no view. The layout is the file's own: a
//! run of sections to the end of the file, each a `u32` count and that many entries; an entry is a value byte, then the
//! Alliance of Light's text and the Union of Fury's, each a `u32` length and its bytes, the NUL included. The names
//! are the studio's.

use super::fields::{
    bytes_of, cut, int_of, new_row, object_of, put_text, set, set_int, stored_string, tables_of,
    take_text,
};
use super::item::sample;
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::text::CodePage;

/// The fewest bytes an entry takes: its value and two empty texts' lengths.
const SMALLEST_ENTRY: u64 = 9;

/// One answer of the priests: the value it answers, then the two texts as stored (the NUL included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriestTalkEntry {
    pub value: u8,
    pub light_text: Vec<u8>,
    pub fury_text: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriestTalkFile {
    pub sections: Vec<Vec<PriestTalkEntry>>,
}

impl PriestTalkFile {
    /// Reads a plain body to its last byte; refused when a count or a text runs past the data.
    pub fn parse(plain: &[u8]) -> Result<Self> {
        let mut r = ByteReader::new(plain, "PriestTalk.SData");
        let mut sections = Vec::new();
        while !r.is_at_end() {
            let count = r.u32()?;
            if u64::from(count) * SMALLEST_ENTRY > r.remaining() as u64 {
                return Err(FormatError::invalid(format!(
                    "PriestTalk.SData section {}: its count of {count} exceeds its data",
                    sections.len() + 1
                )));
            }
            let mut entries = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let value = r.u8()?;
                let light_text = take_text(&mut r)?;
                let fury_text = take_text(&mut r)?;
                entries.push(PriestTalkEntry {
                    value,
                    light_text,
                    fury_text,
                });
            }
            sections.push(entries);
        }
        Ok(Self { sections })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for entries in &self.sections {
            out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
            for e in entries {
                out.push(e.value);
                put_text(&mut out, &e.light_text);
                put_text(&mut out, &e.fury_text);
            }
        }
        out
    }
}

/// The two texts of an entry, by their fields' names.
const TEXTS: [&str; 2] = ["light_text", "fury_text"];

/// The `PriestTalkTable` of `file` (the studio's own): a row per entry in file order, `section` from 1,
/// each text cut at its NUL and read in `page`.
pub(crate) fn to_doc(file: &PriestTalkFile, schema: &Schema, page: CodePage) -> Result<Table> {
    let entry = object_of(schema, "PriestTalk")?;
    let mut rows = Vec::new();
    for (section, entries) in (1u64..).zip(&file.sections) {
        for e in entries {
            let mut row = new_row(schema, entry)?;
            set_int(schema, &mut row, "section", section)?;
            set_int(schema, &mut row, "value", u64::from(e.value))?;
            for (name, stored) in TEXTS.into_iter().zip([&e.light_text, &e.fury_text]) {
                let text = page.decode_lossy(cut(stored)).into_bytes();
                set(schema, &mut row, name, Value::String(text))?;
            }
            rows.push(row);
        }
    }
    let mut root = new_row(schema, object_of(schema, "PriestTalkTable")?)?;
    set(
        schema,
        &mut root,
        "entries",
        Value::Vector(Vector::Tables(rows)),
    )?;
    Ok(root)
}

/// PriestTalk.SData for the table document `root`: each row an entry of its section, in row order. With `base` (the file
/// as it was), a text that reads the same as the base's at the same row keeps its stored bytes, and the base's sections
/// are kept even when no row is left in them. Refused: a section of 0, one past every section and row there, and one
/// below the row before's (the file holds its entries in section order, so the rows stay in it).
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&PriestTalkFile>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<PriestTalkFile> {
    let rows = tables_of(schema, root, "entries")?;
    let was: Vec<&PriestTalkEntry> =
        base.map_or(Vec::new(), |b| b.sections.iter().flatten().collect());
    let mut sections = vec![Vec::new(); base.map_or(0, |b| b.sections.len())];
    let most = sections.len() + rows.len();
    let mut lossy = Vec::new();
    let mut last = 1;
    for (i, row) in rows.iter().enumerate() {
        let section = int_of(schema, row, "section")?;
        last = usize::try_from(section)
            .ok()
            .filter(|s| (last..=most).contains(s))
            .ok_or_else(|| {
                FormatError::invalid(format!(
                    "row {i} is in section {section}: it can be {last} to {most}, as sections are numbered from 1 \
                     and the rows stay in section order"
                ))
            })?;
        let at = last - 1;
        if sections.len() <= at {
            sections.resize_with(at + 1, Vec::new);
        }
        let value = int_of(schema, row, "value")?;
        let value = u8::try_from(value)
            .map_err(|_| FormatError::invalid(format!("row {i}: value {value} is over 255")))?;
        let old = was.get(i);
        let light_text = stored_string(
            page,
            &bytes_of(schema, row, "light_text")?,
            old.map(|w| &w.light_text[..]),
            || format!("{i} light_text"),
            &mut lossy,
        );
        let fury_text = stored_string(
            page,
            &bytes_of(schema, row, "fury_text")?,
            old.map(|w| &w.fury_text[..]),
            || format!("{i} fury_text"),
            &mut lossy,
        );
        sections[at].push(PriestTalkEntry {
            value,
            light_text,
            fury_text,
        });
    }
    if !lossy.is_empty() {
        notes.push(format!(
            "rows {}: a text character has no form in the code page and was written as ?",
            sample(&lossy)
        ));
    }
    Ok(PriestTalkFile { sections })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::fb::Vector;
    use crate::sdata::fields::{bytes_of, int_of, set_int, tables_of};
    use crate::tables::legacy_layout::LAYOUT;
    use crate::tables::{Session, Step, TableDocument};

    /// The grid's path to row `row`'s `field`.
    fn cell(row: usize, field: &str) -> [Step; 3] {
        let f = |name: &str| Step::Field(name.to_owned());
        [f("entries"), Step::Index(row), f(field)]
    }

    fn text(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }

    /// Two sections: two entries, then one.
    fn sample() -> Vec<u8> {
        let mut out = 2u32.to_le_bytes().to_vec();
        for (value, light, fury) in [
            (0u8, &b"light 1\0"[..], &b"fury 1\0"[..]),
            (210, b"\0", b"f\0"),
        ] {
            out.push(value);
            text(&mut out, light);
            text(&mut out, fury);
        }
        out.extend_from_slice(&1u32.to_le_bytes());
        out.push(10);
        text(&mut out, b"light 3\0");
        text(&mut out, b"fury 3\0");
        out
    }

    #[test]
    fn a_run_of_sections_comes_back_byte_for_byte() {
        let bytes = sample();
        let file = PriestTalkFile::parse(&bytes).unwrap();
        let counts: Vec<usize> = file.sections.iter().map(Vec::len).collect();
        assert_eq!(counts, [2, 1]);
        let second = &file.sections[0][1];
        assert_eq!(
            (
                second.value,
                second.light_text.as_slice(),
                second.fury_text.as_slice()
            ),
            (210, &b"\0"[..], &b"f\0"[..])
        );
        assert_eq!(file.sections[1][0].light_text, b"light 3\0");
        assert_eq!(file.write(), bytes);
    }

    #[test]
    fn an_empty_file_has_no_sections() {
        let file = PriestTalkFile::parse(&[]).unwrap();
        assert!(file.sections.is_empty());
        assert!(file.write().is_empty());
        // A section of no entries is kept.
        let empty = 0u32.to_le_bytes();
        assert_eq!(PriestTalkFile::parse(&empty).unwrap().write(), empty);
    }

    #[test]
    fn a_count_or_a_text_past_the_data_is_refused() {
        let bytes = sample();
        // The last text cut short.
        assert!(PriestTalkFile::parse(&bytes[..bytes.len() - 1]).is_err());
        // A count with no room for its entries (each at least 9 bytes).
        let mut many = 3u32.to_le_bytes().to_vec();
        many.extend_from_slice(&[0; 26]);
        let e = PriestTalkFile::parse(&many).unwrap_err().to_string();
        assert!(e.contains("count"), "{e}");
        // Bytes after the last section that are not a whole count.
        let mut tail = bytes.clone();
        tail.extend_from_slice(&[1, 0]);
        assert!(PriestTalkFile::parse(&tail).is_err());
    }

    /// Opens `bytes` as the grid does, through the built-in layout.
    fn opened(bytes: &[u8], page: CodePage) -> (Vec<u8>, super::super::file::SDataFormat) {
        let store = crate::tables::legacy_layout::store().unwrap();
        super::super::file::open("PriestTalk.SData", bytes, LAYOUT, &store, page).unwrap()
    }

    /// Saves `doc` over `bytes`, as the grid does.
    fn saved(
        doc: &TableDocument,
        bytes: &[u8],
        format: super::super::file::SDataFormat,
    ) -> Vec<u8> {
        let store = crate::tables::legacy_layout::store().unwrap();
        format.write(doc, bytes, &store, &mut Vec::new()).unwrap()
    }

    /// The rows of `doc`, to edit as decoded: the grid shows PriestTalk read-only (no rules are written for it, as
    /// for every old client's table).
    fn rows(doc: &mut TableDocument) -> (std::sync::Arc<Schema>, &mut Vec<Table>) {
        let schema = doc.schema.clone();
        let at = schema
            .object(doc.root.object)
            .unwrap()
            .field_index("entries")
            .unwrap();
        let Some(Value::Vector(Vector::Tables(rows))) = doc.root.fields[at].as_mut() else {
            panic!("entries")
        };
        (schema, rows)
    }

    #[test]
    fn it_opens_as_a_row_per_entry_and_saves_as_it_was() {
        let bytes = sample();
        let store = crate::tables::legacy_layout::store().unwrap();
        let (table, format) = opened(&bytes, CodePage::default());
        let doc = TableDocument::decode(&table, &store).unwrap();
        let rows = tables_of(&doc.schema, &doc.root, "entries").unwrap();
        let section = |i: usize| int_of(&doc.schema, &rows[i], "section").unwrap();
        assert_eq!((rows.len(), section(1), section(2)), (3, 1, 2));
        assert_eq!(int_of(&doc.schema, &rows[1], "value").unwrap(), 210);
        assert_eq!(
            bytes_of(&doc.schema, &rows[2], "light_text").unwrap(),
            b"light 3"
        );
        assert!(saved(&doc, &bytes, format) == bytes);
    }

    #[test]
    fn a_row_moved_to_a_new_section_makes_it_and_one_out_of_order_is_refused() {
        let bytes = sample();
        let store = crate::tables::legacy_layout::store().unwrap();
        let (table, format) = opened(&bytes, CodePage::default());
        let mut doc = TableDocument::decode(&table, &store).unwrap();
        let (schema, entries) = rows(&mut doc);
        set_int(&schema, &mut entries[2], "section", 3).unwrap();
        let file = PriestTalkFile::parse(&saved(&doc, &bytes, format)).unwrap();
        let counts: Vec<usize> = file.sections.iter().map(Vec::len).collect();
        assert_eq!(counts, [2, 0, 1]);
        assert_eq!(file.sections[2][0].light_text, b"light 3\0");
        for section in [2, 0] {
            let (schema, entries) = rows(&mut doc);
            set_int(&schema, &mut entries[0], "section", section).unwrap();
            let e = format
                .write(&doc, &bytes, &store, &mut Vec::new())
                .unwrap_err()
                .to_string();
            assert!(
                e.contains("row 1 is in section 1") || e.contains("row 0 is in section 0"),
                "{e}"
            );
        }
    }

    /// The grid edits a text and a value; a section and the rows stay as the file has them.
    #[test]
    fn the_grid_edits_a_text_and_a_value_but_not_a_section_nor_the_rows() {
        let bytes = sample();
        let store = crate::tables::legacy_layout::store().unwrap();
        let (table, format) = opened(&bytes, CodePage::default());
        let mut session = Session::open(&table, &store, CodePage::default()).unwrap();
        session.set(&cell(2, "light_text"), "new words").unwrap();
        session.set(&cell(2, "value"), "7").unwrap();
        let e = session
            .set(&cell(0, "section"), "2")
            .unwrap_err()
            .to_string();
        assert!(e.contains("section is locked"), "{e}");
        let list = [Step::Field("entries".to_owned())];
        let e = session
            .insert_row(&list, None, None)
            .unwrap_err()
            .to_string();
        assert!(e.contains("keep their count and order"), "{e}");
        let file = PriestTalkFile::parse(&saved(&session.doc, &bytes, format)).unwrap();
        assert_eq!(file.sections[1][0].light_text, b"new words\0");
        assert_eq!(file.sections[1][0].value, 7);
    }

    /// Real (as above): each client's PriestTalk opened as the grid opens it, in the default code page and in Korean's,
    /// saves as it was; one text edited in the grid (row 40's Union of Fury text) reaches the document and, saved over a
    /// copy, changes that text's length and bytes and no other byte: every other text keeps its stored bytes.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn an_edited_text_changes_only_its_own_bytes() {
        let Some(talks) = real_talks() else { return };
        let store = crate::tables::legacy_layout::store().unwrap();
        for (client, bytes) in &talks {
            let file = PriestTalkFile::parse(bytes).unwrap();
            // Row 40 is section 2's 16th entry (25 + 15).
            let (s, k) = (1, 15);
            let before = PriestTalkFile {
                sections: [&file.sections[..s], &[file.sections[s][..k].to_vec()]].concat(),
            };
            let entry = &file.sections[s][k];
            let at = before.write().len() + 1 + 4 + entry.light_text.len();
            let end = at + 4 + entry.fury_text.len();
            for (page, text) in [
                (CodePage::default(), "Edited."),
                (CodePage::from_label("euc-kr").unwrap(), "수정한 대사"),
            ] {
                let (table, format) = opened(bytes, page);
                let mut session = Session::open(&table, &store, page).unwrap();
                assert!(saved(&session.doc, bytes, format) == *bytes, "{client}");
                session.set(&cell(40, "fury_text"), text).unwrap();
                let entries = tables_of(&session.doc.schema, &session.doc.root, "entries").unwrap();
                let shown = bytes_of(&session.doc.schema, &entries[40], "fury_text").unwrap();
                assert_eq!(shown, text.as_bytes(), "{client}");
                // The save is made in memory, from the sample's bytes; nothing is written.
                let now = saved(&session.doc, bytes, format);
                let new = [page.encode_exact(text).unwrap(), vec![0]].concat();
                let mut expected = bytes[..at].to_vec();
                expected.extend_from_slice(&(new.len() as u32).to_le_bytes());
                expected.extend_from_slice(&new);
                expected.extend_from_slice(&bytes[end..]);
                assert!(now == expected, "{client} {}", page.label());
            }
        }
    }

    /// Each client's PriestTalk (`STUDIO_LEGACY_SAMPLES`).
    fn real_talks() -> Option<Vec<(&'static str, Vec<u8>)>> {
        let talks = crate::sdata::tests::real_files(b"\\npc\\priesttalk.sdata")?;
        assert_eq!(talks.len(), 4);
        Some(talks)
    }

    /// Real: the four clients' PriestTalk read as 4 sections of 86 entries and written back byte for byte, and opened as
    /// the grid opens it and saved unchanged.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn the_four_clients_priest_talks_save_byte_for_byte() {
        let Some(talks) = real_talks() else { return };
        let store = crate::tables::legacy_layout::store().unwrap();
        for (client, bytes) in &talks {
            let file = PriestTalkFile::parse(bytes).unwrap();
            let counts: Vec<usize> = file.sections.iter().map(Vec::len).collect();
            assert_eq!(counts, [25, 19, 21, 21], "{client}");
            assert!(file.write() == *bytes, "{client}");
            let (table, format) = opened(bytes, CodePage::default());
            let doc = TableDocument::decode(&table, &store).unwrap();
            assert_eq!(
                tables_of(&doc.schema, &doc.root, "entries").unwrap().len(),
                86
            );
            assert!(saved(&doc, bytes, format) == *bytes, "{client}");
        }
    }
}
