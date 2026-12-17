//! The effect files a table's rows name, each below `Effect\`: for "Used by" of an effect. A monster's record names its
//! own, a weapon's one of four files by number, a map the file of its placed effects. A skill names none: which it plays
//! is in the game's code (the studio's own tables only).

use super::TableDocument;
use crate::error::Result;
use crate::file_name::decode_ansi;
use crate::sdata::fields::{bytes_of, int_of, structs_of, tables_of};

/// A row naming an effect file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectName {
    /// The root list its row is in; empty for the file itself.
    pub list: &'static str,
    pub row: usize,
    /// When the game plays it, in words.
    pub what: &'static str,
    pub file: String,
}

/// `LoadItemEffectFiles`: the file of a weapon's number; any other is none.
const ITEM_FILES: [&str; 4] = ["item_L.EFT", "item_F.EFT", "item_E.EFT", "item_W.EFT"];
/// A record's effect files.
const MODEL_FILES: [&str; 4] = [
    "effect file 1",
    "effect file 2",
    "effect file 3",
    "effect file 4",
];
/// Whose sequences stay on a model's bones.
const MODEL_EVENTS: &str = "monster.EFT";

/// The effect files the rows of `doc` name: a model list (`MON_`), a weapon list (`ITM_`) or a map; nothing of
/// any other table.
pub fn effect_names(doc: &TableDocument) -> Result<Vec<EffectName>> {
    let (schema, root) = (&*doc.schema, &doc.root);
    let text = |row, field| -> Result<String> {
        let bytes = bytes_of(schema, row, field)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Ok(decode_ansi(&bytes[..end]))
    };
    let mut out = Vec::new();
    let mut put = |list, row, what, file: String| {
        if !file.is_empty() {
            let name = EffectName {
                list,
                row,
                what,
                file,
            };
            out.push(name);
        }
    };
    match &doc.schema_id {
        b"MON_" => {
            for (i, row) in tables_of(schema, root, "records")?.iter().enumerate() {
                let files = tables_of(schema, row, "sounds")?.iter().skip(4);
                for (file, what) in files.zip(MODEL_FILES) {
                    put("records", i, what, text(file, "bytes")?);
                }
                let fifth = text(row, "extended_reference")?;
                put("records", i, "effect file 5", fifth);
                if !structs_of(schema, row, "events", ["bone"])?.is_empty() {
                    put("records", i, "stays on a bone", MODEL_EVENTS.to_owned());
                }
            }
        }
        b"ITM_" => {
            for (i, row) in tables_of(schema, root, "entries")?.iter().enumerate() {
                let file = ITEM_FILES.get(int_of(schema, row, "effect")? as u32 as usize);
                let file = file.copied().unwrap_or_default();
                put("entries", i, "weapon effect", file.to_owned());
            }
        }
        _ => {}
    }
    Ok(out)
}

/// An effect's path or a name the game asks for, so that two of one file are equal: without `Data\`, `Effect\` and its
/// ending, in lower case.
pub fn effect_key(path: &str) -> String {
    let lower = path.replace('/', "\\").to_ascii_lowercase();
    let path = lower.strip_prefix("data\\").unwrap_or(&lower);
    let path = path.strip_prefix("effect\\").unwrap_or(path);
    let ends = [".eft", ".ef2", ".ef3"];
    let bare = ends.iter().find_map(|end| path.strip_suffix(end));
    bare.unwrap_or(path).to_owned()
}
