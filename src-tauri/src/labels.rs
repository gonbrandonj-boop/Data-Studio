//! The names a table's rows give to ids elsewhere: an item's, a monster's, an NPC's, a map's. A client's ids are named from
//! that client's own tables ([`crate::own_names`]).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use studio_formats::table_kind::fourcc_text;
use studio_formats::tables::labels::{Label, LabelRule, LabelSource, StoredRow, Target, read_rows};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{TableDocument, rules_for};

/// A table labels come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Table {
    Item,
    Mons,
    Npcq,
    Skil,
    Seti,
    Cash,
    Dlcl,
    Smsg,
}

impl Table {
    pub(crate) const ALL: [Self; 8] = [
        Self::Item,
        Self::Mons,
        Self::Npcq,
        Self::Skil,
        Self::Seti,
        Self::Cash,
        Self::Dlcl,
        Self::Smsg,
    ];

    pub(crate) fn schema_id(self) -> &'static [u8; 4] {
        match self {
            Self::Item => b"ITEM",
            Self::Mons => b"MONS",
            Self::Npcq => b"NPCQ",
            Self::Skil => b"SKIL",
            Self::Seti => b"SETI",
            Self::Cash => b"CASH",
            Self::Dlcl => b"DLCL",
            Self::Smsg => b"SMSG",
        }
    }
}

/// Names by key, by what they name.
pub(crate) type Names = HashMap<Target, HashMap<u64, String>>;

/// No names at all.
pub struct NoLabels;

impl LabelSource for NoLabels {
    fn label(&self, _: Target, _: u64) -> Option<Label> {
        None
    }

    fn covers(&self, _: Target) -> bool {
        false
    }

    fn cache_key(&self) -> Option<u64> {
        Some(u64::MAX)
    }
}

/// The names `doc` gives read as `table` (its rules), by target and key.
pub(crate) fn names_in(doc: &TableDocument, table: Table, page: CodePage) -> Result<Names, String> {
    Ok(names_by_target(stored(doc, table)?, page))
}

/// A name source's rows as [`read_rows`] copied them: its target and label rule.
pub(crate) struct NameSource {
    target: Target,
    label: LabelRule,
    rows: Vec<StoredRow>,
}

/// Copies the keys and stored names of every name source of a table's rules ([`RowRule::names`]) out of `doc`, one pass
/// per list. Nothing is decoded, so an open document is read briefly while the lock on the tables is held;
/// [`names_by_target`] does the rest.
///
/// [`RowRule::names`]: studio_formats::tables::rules::RowRule::names
pub(crate) fn stored(doc: &TableDocument, table: Table) -> Result<Vec<NameSource>, String> {
    let schema_id = doc.schema_id;
    if schema_id != *table.schema_id() {
        return Err(format!(
            "the entry holds a {} table, not {}",
            fourcc_text(&schema_id),
            fourcc_text(table.schema_id())
        ));
    }
    let rules =
        rules_for(&schema_id).ok_or_else(|| format!("no rules for {}", fourcc_text(&schema_id)))?;
    let named = rules.rows.iter().filter_map(|row| {
        let ((target, key), label) = (row.names?, row.label?);
        Some((row.field, target, key, label))
    });
    named
        .map(|(list, target, key, label)| {
            let rows = read_rows(doc, list, key, &[&label], &[]).map_err(|e| e.to_string())?;
            Ok(NameSource {
                target,
                label,
                rows,
            })
        })
        .collect()
}

/// The names in what [`stored`] copied. The first row with a key keeps it, as the client's first-match lookups do.
pub(crate) fn names_by_target(sources: Vec<NameSource>, page: CodePage) -> Names {
    let mut out = Names::new();
    for source in sources {
        let mut names = HashMap::with_capacity(source.rows.len());
        for row in &source.rows {
            if let Entry::Vacant(slot) = names.entry(row.key) {
                let name = row.names.first().and_then(Option::as_ref);
                slot.insert(name.map_or_else(String::new, |t| t.show(&source.label, page)));
            }
        }
        out.insert(source.target, names);
    }
    out
}
