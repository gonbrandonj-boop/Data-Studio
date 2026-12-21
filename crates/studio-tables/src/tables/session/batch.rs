//! Batch edit: one operation on a column of many rows, and what it would change before it is made.

use serde::Serialize;

use super::draft::Restore;
use super::transfer::SAMPLE_ROWS;
use super::{Edit, Result, Session, Step, as_shown, default_bits, refuse, shown_fields};
use crate::fb::{Scalar, Value, Vector};
use crate::server_tables::is_plain;
use crate::tables::cells::{apply_batch, show_scalar};
use crate::tables::path::{At, Inline, resolve, resolve_container};
use crate::tables::rules::FieldKind;

/// What a batch edit would change: how many of `rows` get another value stored, and the first 20 of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPreview {
    pub rows: usize,
    pub changes: usize,
    pub sample: Vec<BatchChange>,
}

/// One value a batch edit would change, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchChange {
    pub row: usize,
    pub old: String,
    pub new: String,
}

impl Session {
    /// Applies `op` (`=v`, `+n`, `-n`, `*f`, or for text `=text` and [`find_and_replace`]'s) to column `column` of the
    /// given rows of the list at `list`, as one undo step. Every value is checked before anything changes.
    pub fn batch(
        &mut self,
        list: &[Step],
        rows: &[usize],
        column: &str,
        op: &str,
    ) -> Result<usize> {
        let edits = self.batch_edits(list, rows, column, op)?;
        let count = edits.len();
        if count > 0 {
            let edits = edits.into_iter().map(|(_, edit)| edit);
            self.commit(Edit::Group(edits.collect()))?;
        }
        Ok(count)
    }

    /// What [`Session::batch`] would write, and refuses what it would refuse: the edits are made and taken back, with no
    /// undo step and no new revision, so the values are read as the list will show them.
    pub fn batch_preview(
        &mut self,
        list: &[Step],
        rows: &[usize],
        column: &str,
        op: &str,
    ) -> Result<BatchPreview> {
        let edits = self.batch_edits(list, rows, column, op)?;
        let (changed, edits): (Vec<usize>, Vec<Edit>) = edits.into_iter().unzip();
        let first = &changed[..changed.len().min(SAMPLE_ROWS)];
        let edits = Edit::Group(edits);
        let edits = self.keep_numbers(edits)?;
        self.keep_keys(&edits)?;
        let before = self.column_texts(list, first, column)?;
        self.apply(&edits)?;
        let draft = Restore {
            undo: edits.inverse(),
            session: self,
        };
        draft.session.refuse_new_gap(&edits)?;
        let after = draft.session.column_texts(list, first, column)?;
        let values = first.iter().zip(before.into_iter().zip(after));
        Ok(BatchPreview {
            rows: rows.len(),
            changes: changed.len(),
            sample: values
                .map(|(&row, (old, new))| BatchChange { row, old, new })
                .collect(),
        })
    }

    /// The text of column `column` in each of `rows`; a list of tables builds no other cell.
    pub(super) fn column_texts(
        &self,
        list: &[Step],
        rows: &[usize],
        column: &str,
    ) -> Result<Vec<String>> {
        let missing = || refuse(format!("no column {column}"));
        let schema = self.schema();
        if let At::Vector(Vector::Tables(items)) = resolve_container(schema, &self.doc.root, list)?
        {
            let object = schema.object(self.list_object(list)?)?;
            let at = self
                .table_columns(object, &[])
                .iter()
                .position(|c| c.key == column)
                .ok_or_else(missing)?;
            let shown = shown_fields(schema, object).nth(at).ok_or_else(missing)?;
            let text = |&r: &usize| items.get(r).map(|t| self.shown_cell(r, t, shown).text);
            return Ok(rows.iter().map(|r| text(r).unwrap_or_default()).collect());
        }
        let view = self.view_sorted(list, 0, usize::MAX, "", &[], None)?;
        let at = view.columns.iter().position(|c| c.key == column);
        let at = at.ok_or_else(missing)?;
        let text = |&r: &usize| view.rows.get(r).map(|row| row.cells[at].text.clone());
        Ok(rows.iter().map(|r| text(r).unwrap_or_default()).collect())
    }

    /// The edits of [`Session::batch`] and their rows, every value checked; a row that stores its value already has none.
    fn batch_edits(
        &self,
        list: &[Step],
        rows: &[usize],
        column: &str,
        op: &str,
    ) -> Result<Vec<(usize, Edit)>> {
        self.require_editable()?;
        self.refuse_key_copy(list, column)?;
        let replace = find_and_replace(op)?;
        let mut edits = Vec::new();
        for &r in rows {
            let mut path = list.to_vec();
            path.push(Step::Index(r));
            if column != "value" {
                path.push(Step::Field(column.to_owned()));
            }
            let (current, decimals) = self.number_at(&path)?;
            let text = match current {
                Some(_) if decimals.is_some() && op.trim().starts_with('=') => {
                    op.trim()[1..].to_owned()
                }
                Some(s) => {
                    if let (Some(most), Some(n)) = (decimals, op.trim().strip_prefix(['+', '-']))
                        && !is_plain(n, most)
                    {
                        return Err(refuse(format!(
                            "{n} cannot be added to {column}: it takes numbers with {most} decimals at most"
                        )));
                    }
                    let next = apply_batch(s, op).map_err(|e| refuse(format!("row {r}: {e}")))?;
                    match next.as_f64() {
                        // 0.1 * 3 is 0.30000000000000004, which a percent cannot hold.
                        Some(v) if decimals == Some(4) => {
                            ((v * 10_000.0).round() / 10_000.0).to_string()
                        }
                        _ => show_scalar(next),
                    }
                }
                None => match (&replace, op.strip_prefix('=')) {
                    (Some(replace), _) => {
                        let now = self.column_texts(list, &[r], column)?.concat();
                        match replace.in_text(&now) {
                            Some(next) => next,
                            None => continue,
                        }
                    }
                    (None, Some(t)) => t.to_owned(),
                    (None, None) => {
                        return Err(refuse(format!("{column} is text: only =text applies")));
                    }
                },
            };
            let edit = self.edit_alone(&path, &text);
            let edit = edit.map_err(|e| refuse(format!("row {r}: {e}")))?;
            if self.stores_another(&edit) {
                edits.push((r, edit));
            }
        }
        Ok(edits)
    }

    /// The number at `path` as it is shown, when it is one, and the decimals its server column takes (a number typed
    /// with more is refused, not rounded).
    pub(super) fn number_at(&self, path: &[Step]) -> Result<(Option<Scalar>, Option<usize>)> {
        let mut decimals = None;
        let current = match resolve(self.schema(), &self.doc.root, path)? {
            At::Slot(t, i) => {
                let object = self.schema().object(t.object)?;
                let field = &object.fields[i];
                let rule = self.field_kind(object, field);
                decimals = match rule {
                    Some(FieldKind::UpTo(_)) => Some(0),
                    Some(FieldKind::Percent) => Some(4),
                    _ => None,
                };
                match &t.fields[i] {
                    Some(Value::Scalar(s)) => Some(as_shown(rule, *s)),
                    None if field.ty.base.is_scalar() => {
                        let default = Scalar::new(field.ty.base, default_bits(field));
                        Some(as_shown(rule, default))
                    }
                    _ => None,
                }
            }
            At::Bytes(b, Inline::Scalar(base)) => Some(Scalar::from_le(base, b)),
            At::Element(Vector::Scalars { base, bytes }, i) => {
                Some(Scalar::from_le(*base, &bytes[i * base.size()..]))
            }
            _ => None,
        };
        Ok((current, decimals))
    }

    /// Whether `edit` stores another value than the one there (a default written out is the same as none).
    pub(super) fn stores_another(&self, edit: &Edit) -> bool {
        match edit {
            Edit::Group(edits) => edits.iter().any(|e| self.stores_another(e)),
            Edit::Bytes { old, new, .. } | Edit::Str { old, new, .. } => old != new,
            Edit::Slot {
                path,
                old: Some(Value::Scalar(old)),
                new: None,
            } => match resolve(self.schema(), &self.doc.root, path) {
                Ok(At::Slot(t, i)) => (self.schema().object(t.object))
                    .map_or(true, |object| old.bits != default_bits(&object.fields[i])),
                _ => true,
            },
            Edit::Slot { old, new, .. } => old != new,
            _ => true,
        }
    }
}

/// A find and replace in text.
struct Replace {
    find: String,
    with: String,
    /// Upper and lower case are one: "wolf" finds "Wolf" and "WOLF".
    any_case: bool,
}

impl Replace {
    /// `text` with every place the words are found replaced, left to right, a place found never looked into again;
    /// `None` when they are in none.
    fn in_text(&self, text: &str) -> Option<String> {
        if !self.any_case {
            return text
                .contains(self.find.as_str())
                .then(|| text.replace(self.find.as_str(), &self.with));
        }
        let needle: Vec<char> = self.find.chars().flat_map(char::to_lowercase).collect();
        let mut out = String::with_capacity(text.len());
        let (mut rest, mut found) = (text, false);
        while let Some(c) = rest.chars().next() {
            let taken = match starts_any_case(rest, &needle) {
                Some(len) => {
                    out.push_str(&self.with);
                    found = true;
                    len
                }
                None => {
                    out.push(c);
                    c.len_utf8()
                }
            };
            rest = &rest[taken..];
        }
        found.then_some(out)
    }
}

/// How many bytes at the start of `text` are `needle` when put in lower case, when `text` starts with it. `needle` is
/// in lower case and not empty.
fn starts_any_case(text: &str, needle: &[char]) -> Option<usize> {
    let mut at = 0;
    for (i, c) in text.char_indices() {
        if at == needle.len() {
            return Some(i);
        }
        for lower in c.to_lowercase() {
            if needle.get(at) != Some(&lower) {
                return None;
            }
            at += 1;
        }
    }
    (at == needle.len()).then_some(text.len())
}

/// The words of a find and replace in text: `/` and the JSON of what is looked for and what takes its place, case and
/// all; a third word `"i"` takes upper and lower case as one. `None` for any other operation.
fn find_and_replace(op: &str) -> Result<Option<Replace>> {
    let Some(words) = op.strip_prefix('/') else {
        return Ok(None);
    };
    let not_one = || refuse("that is not a find and replace");
    let words: Vec<String> = serde_json::from_str(words).map_err(|_| not_one())?;
    let any_case = match words.get(2).map(String::as_str) {
        None => false,
        Some("i") => true,
        Some(_) => return Err(not_one()),
    };
    let [find, with] = words
        .get(..2)
        .and_then(|w| <&[String; 2]>::try_from(w).ok())
        .ok_or_else(not_one)?;
    if words.len() > 3 {
        return Err(not_one());
    }
    if find.is_empty() {
        return Err(refuse("type the text to look for"));
    }
    Ok(Some(Replace {
        find: find.clone(),
        with: with.clone(),
        any_case,
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::create_tests::{item_file, monster_file, open};
    use super::*;

    fn items() -> [Step; 1] {
        [Step::Field("items".to_owned())]
    }

    #[test]
    fn a_preview_shows_what_apply_then_writes_and_changes_nothing() {
        let (mut s, _, store) = open("Item.SData", &item_file());
        for (column, op) in [
            ("required_level", "+5"),
            ("required_level", "*1.5"),
            ("required_level", "=40"),
            ("str", "=7"),
            ("name_text", "=Blade"),
            ("record18", "=2"),
        ] {
            let rows = [2, 0, 1];
            let (was, revision) = (s.save_bytes(&store).unwrap(), s.revision());
            let before = s.column_texts(&items(), &rows, column).unwrap();
            let plan = s.batch_preview(&items(), &rows, column, op).unwrap();
            assert_eq!(s.revision(), revision, "{column} {op}");
            assert!(!s.can_undo() && !s.dirty());
            assert_eq!(s.save_bytes(&store).unwrap(), was, "{column} {op}");
            let written = s.batch(&items(), &rows, column, op).unwrap();
            assert_eq!(written, plan.changes, "{column} {op}");
            let after = s.column_texts(&items(), &rows, column).unwrap();
            let wrote: Vec<BatchChange> = (rows.iter().zip(before.into_iter().zip(after)))
                .filter(|(_, (old, new))| old != new)
                .map(|(&row, (old, new))| BatchChange { row, old, new })
                .collect();
            assert_eq!((plan.rows, plan.changes), (3, wrote.len()));
            assert_eq!(plan.sample, wrote, "{column} {op}");
            assert!(plan.changes > 0, "{column} {op}");
            s.undo().unwrap();
            s = open("Item.SData", &item_file()).0;
        }
        // The axe is 40 already: two of three change.
        let plan = s.batch_preview(&items(), &[0, 1, 2], "required_level", "=40");
        assert_eq!(plan.unwrap().changes, 2);
    }

    /// What is stored counts, not what the list shows: an item's record holds a copy of the level (item_record.rs).
    #[test]
    fn a_value_shown_the_same_and_stored_differently_counts_and_apply_says_the_same_number() {
        let (mut s, _, _) = open("Item.SData", &item_file());
        s.set(&row_of(0, &["required_level"]), "40").unwrap();
        s.set(&row_of(0, &["fixed_record", "4"]), "39").unwrap();
        let op = "=40";
        // The axe (row 1) is 40 in both places, the bow 12.
        let plan = |s: &mut Session| {
            let plan = s.batch_preview(&items(), &[0, 1, 2], "required_level", op);
            plan.unwrap()
        };
        let write = |s: &mut Session| s.batch(&items(), &[0, 1, 2], "required_level", op);
        assert_eq!(plan(&mut s).changes, 2);
        assert_eq!(write(&mut s).unwrap(), 2);
        assert_eq!(plan(&mut s).changes, 0);
        // Nothing to write: no undo step for it.
        let steps = s.unsaved();
        assert_eq!(write(&mut s).unwrap(), 0);
        assert_eq!(s.unsaved(), steps);
    }

    #[test]
    fn find_and_replace_changes_the_rows_that_hold_the_text_and_refuses_numbers() {
        let (mut s, _, _) = open("Item.SData", &item_file());
        let all = [0, 1, 2];
        let names = |s: &Session| s.column_texts(&items(), &all, "name_text").unwrap();
        let before = names(&s);
        let first = before[1].chars().next().unwrap();
        let op = format!("/{}", serde_json::json!([first.to_string(), "=/é"]));
        let held = before.iter().filter(|n| n.contains(first)).count();
        let plan = s.batch_preview(&items(), &all, "name_text", &op).unwrap();
        assert_eq!((plan.rows, plan.changes), (3, held));
        assert_eq!(s.batch(&items(), &all, "name_text", &op).unwrap(), held);
        let after: Vec<String> = before.iter().map(|n| n.replace(first, "=/é")).collect();
        assert_eq!(names(&s), after);
        s.undo().unwrap();
        assert_eq!(names(&s), before);
        for (column, op) in [
            ("required_level", r#"/["1","2"]"#),
            ("name_text", r#"/["","2"]"#),
            ("name_text", "/x"),
            ("name_text", r#"/["a"]"#),
            ("name_text", r#"/["a","b","I"]"#),
            ("name_text", r#"/["a","b","i","i"]"#),
            ("name_text", r#"/["a",2]"#),
        ] {
            assert!(
                s.batch(&items(), &all, column, op).is_err(),
                "{column} {op}"
            );
        }
    }

    #[test]
    fn a_find_in_any_case_takes_upper_and_lower_as_one_and_only_when_asked() {
        let any = |find: &str, with: &str, text: &str| {
            let op = format!("/{}", serde_json::json!([find, with, "i"]));
            find_and_replace(&op).unwrap().unwrap().in_text(text)
        };
        assert_eq!(
            any("wolf", "Fox", "Wolf, WOLF and wolfwolf").unwrap(),
            "Fox, Fox and FoxFox"
        );
        // What is put in is not looked into again, and a place found is not found twice.
        assert_eq!(any("aa", "a", "AAAaa").unwrap(), "aaa");
        assert_eq!(any("É", "e", "é and É").unwrap(), "e and e");
        // A letter whose lower case is two (İ) is found whole or not at all.
        assert_eq!(any("i\u{307}", "x", "İi").unwrap(), "xi");
        assert_eq!(any("wolf", "Fox", "Bear"), None);
        assert_eq!(any("wolf", "Fox", ""), None);
        // As typed, when not asked for: the row is left alone.
        let (mut s, _, _) = open("Item.SData", &item_file());
        let all = [0, 1, 2];
        let names = |s: &Session| s.column_texts(&items(), &all, "name_text").unwrap();
        let before = names(&s);
        let upper = before[1].to_uppercase();
        assert_ne!(
            upper, before[1],
            "the fixture's name has a lower-case letter"
        );
        let exact = format!("/{}", serde_json::json!([upper, "x"]));
        assert_eq!(
            s.batch_preview(&items(), &all, "name_text", &exact)
                .unwrap()
                .changes,
            0
        );
        let loose = format!("/{}", serde_json::json!([upper, "x", "i"]));
        let held = before
            .iter()
            .filter(|n| n.to_uppercase().contains(&upper))
            .count();
        assert_eq!(s.batch(&items(), &all, "name_text", &loose).unwrap(), held);
        assert_eq!(names(&s)[1], "x");
        s.undo().unwrap();
        assert_eq!(names(&s), before);
    }

    #[test]
    fn a_small_difference_is_a_change() {
        let (mut s, _, _) = open("Monster.SData", &monster_file());
        let list = [Step::Field("monsters".to_owned())];
        s.batch(&list, &[0], "dyeing_size", "=1.00001").unwrap();
        let plan = s.batch_preview(&list, &[0], "dyeing_size", "=1").unwrap();
        assert_eq!(plan.changes, 1);
    }

    fn row_of(row: usize, fields: &[&str]) -> Vec<Step> {
        let mut path = items().to_vec();
        path.push(Step::Index(row));
        path.extend(fields.iter().map(|f| match f.parse() {
            Ok(n) => Step::Index(n),
            Err(_) => Step::Field((*f).to_owned()),
        }));
        path
    }

    #[test]
    fn a_preview_refuses_what_apply_refuses_and_keeps_undo_and_redo() {
        let (mut s, _, _) = open("Item.SData", &item_file());
        s.batch(&items(), &[0], "required_level", "=9").unwrap();
        s.undo().unwrap();
        for (column, op) in [
            ("required_level", "=70000"),
            ("required_level", "-6"),
            ("required_level", "x"),
            ("name_text", "+1"),
            ("key", "=7"),
            ("nothing", "=1"),
        ] {
            let said = s.batch_preview(&items(), &[0, 1], column, op).unwrap_err();
            let refused = s.batch(&items(), &[0, 1], column, op).unwrap_err();
            assert_eq!(said.to_string(), refused.to_string(), "{column} {op}");
        }
        s.batch_preview(&items(), &[0, 1], "required_level", "=8")
            .unwrap();
        assert!(s.can_redo() && !s.can_undo());
    }
}
