//! The texts of an Episode 8 language file as an import ([`super::transfer`]): they go into the rows with the same key.

use super::transfer::{ImportSkipped, SAMPLE_ROWS, STALE};
use super::{
    At, CellKind, Edit, ImportColumn, ImportPlan, Result, Session, Step, number_at, refuse,
    resolve, show_codepage, show_utf8,
};
use crate::sdata::ep8_texts::LanguageFile;
use crate::tables::text::is_hex_form;

fn has_letter(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

impl Session {
    /// What importing the language file `name` into the list at `list` would change; changes nothing. Only texts are
    /// written. Left out and listed in [`ImportPlan::skipped`]: a key without a row, an empty text where the table has one, a
    /// text without a letter where the table's has one , a text that is none in the code page, one for a bonus
    /// the set does not have, and one for rows of the same key that have different texts now.
    pub fn texts_plan(&self, list: &[Step], name: &str, file: &[u8]) -> Result<ImportPlan> {
        Ok(self.plan_texts(list, name, file)?.0)
    }

    /// Imports the file as [`Session::texts_plan`] planned it, as one undo step; refused, changing nothing, unless `token`
    /// still names this table's revision, this file and the code page. Returns the cells changed.
    pub fn texts_previewed(
        &mut self,
        list: &[Step],
        name: &str,
        file: &[u8],
        token: &str,
    ) -> Result<usize> {
        let (plan, edits) = self.plan_texts(list, name, file)?;
        if token != plan.token {
            return Err(refuse(STALE));
        }
        self.apply_plan(&plan, edits)
    }

    fn plan_texts(
        &self,
        list: &[Step],
        name: &str,
        bytes: &[u8],
    ) -> Result<(ImportPlan, Vec<Edit>)> {
        self.require_editable()?;
        let (schema, root, page) = (self.schema(), &self.doc.root, self.code_page);
        let file = LanguageFile::read(name, bytes, self.doc.schema_id, list)?;
        let rows = file.table_rows(schema, root)?;
        let key_of = |key: &[i64]| {
            let key: Vec<String> = key.iter().map(i64::to_string).collect();
            key.join(":")
        };
        let key = ImportColumn {
            source: file.key_columns().join(":"),
            target: Some(file.key().to_owned()),
            note: Some("finds the row: never written".to_owned()),
        };
        let columns = file.columns.iter().map(|c| ImportColumn {
            source: c.source.clone(),
            target: Some(c.label.clone()),
            note: (c.to.len() > 1).then(|| "and name_text".to_owned()),
        });
        let sample = file.rows.iter().take(SAMPLE_ROWS).map(|(key, texts)| {
            let texts = texts.iter().map(|t| show_codepage(t, page));
            std::iter::once(key_of(key)).chain(texts).collect()
        });
        let mut plan = ImportPlan {
            header: true,
            columns: std::iter::once(key).chain(columns).collect(),
            key: Some(file.key().to_owned()),
            rows: file.rows.len(),
            changes: 0,
            added: 0,
            added_keys: Vec::new(),
            taken: 0,
            problems: Vec::new(),
            more_problems: 0,
            skipped: Vec::new(),
            sample: sample.collect(),
            token: self.token_of(bytes, &format!("{list:?}|{name}")),
        };
        let mut no_row = ImportSkipped::new("Keys with no row in this table (no row is added)");
        let mut empty = ImportSkipped::new(
            "Texts that are empty or have no letters in the file (the table keeps its own)",
        );
        let mut foreign =
            ImportSkipped::new("Texts this code page cannot hold (the table keeps its own)");
        let mut no_bonus =
            ImportSkipped::new("Texts for a bonus the set does not have (not written)");
        let mut differ =
            ImportSkipped::new("Rows that share a key and have different texts now (not written)");
        let mut edits = Vec::new();
        for (line, (key, texts)) in file.rows.iter().enumerate() {
            let Some(rows) = rows.get(key) else {
                no_row.add(key_of(key));
                continue;
            };
            for (column, text) in file.columns.iter().zip(texts) {
                let place = || format!("{} {}", key_of(key), column.label);
                let blank = text.trim_ascii().is_empty();
                let (mut changes, mut own) = (Vec::new(), Vec::new());
                for (row, field) in rows
                    .iter()
                    .flat_map(|r| column.to.iter().map(move |f| (r, f)))
                {
                    let path = [row.as_slice(), field].concat();
                    let At::Slot(table, i) = resolve(schema, root, &path)? else {
                        return Err(refuse(format!("{} is no text of this table", column.label)));
                    };
                    let cell = self.table_cell(table, i);
                    let new = match cell.kind {
                        CellKind::Utf8 => show_utf8(file.unicode(text, page).as_bytes()),
                        _ => show_codepage(text, page),
                    };
                    let same = cell.text == new || blank && cell.text.trim().is_empty();
                    if !same {
                        changes.push((path, new));
                    }
                    own.push(cell.text);
                }
                if changes.is_empty() {
                    continue;
                }
                if blank {
                    empty.add(place());
                    continue;
                }
                if page.decode_exact(text).is_none() {
                    foreign.add(place());
                    continue;
                }
                // Text in the hex form cannot be read in this code page: it may be a name.
                let named = |own: &String| has_letter(own) || is_hex_form(own);
                if !has_letter(&page.decode_lossy(text)) && own.iter().any(named) {
                    empty.add(place());
                    continue;
                }
                // Such as a duplicated mall product with a name of its own.
                let fields = column.to.len();
                if own.chunks(fields).any(|row| row != &own[..fields]) {
                    differ.add(place());
                    continue;
                }
                for (path, new) in changes {
                    // A set's bonus has a switch beside its text.
                    let switch = [&path[..path.len() - 1], &[Step::Field("present".into())]];
                    if number_at(schema, root, &switch.concat()).as_deref() == Some("false") {
                        no_bonus.add(place());
                        continue;
                    }
                    match self.edit_for(&path, &new) {
                        Ok(edit) => edits.push(edit),
                        Err(e) => plan.problem(line + 1, format!("{}: {e}", place())),
                    }
                }
            }
        }
        plan.changes = edits.len();
        plan.skipped = [no_row, empty, foreign, no_bonus, differ]
            .into_iter()
            .filter(|s| s.count > 0)
            .collect();
        Ok((plan, edits))
    }
}
