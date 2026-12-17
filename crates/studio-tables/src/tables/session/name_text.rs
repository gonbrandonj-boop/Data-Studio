//! The name of an item's enchant material, written at the end of the item's description by a pattern: on a line of its
//! own, as shStudio does, unless the pattern starts with a space. A line that shStudio or an earlier run wrote is replaced
//! where it stands.

use std::collections::HashMap;

use super::batch::BatchChange;
use super::transfer::{ImportSkipped, SAMPLE_ROWS};
use super::{Edit, Result, Session, Step, refuse};
use crate::tables::labels::{Formula, key_of};
use crate::tables::text::{is_hex_form, parse_codepage};

/// What stands for the material's name in a pattern.
pub const NAME: &str = "{name}";
/// The bytes of a text the client reads, less the 0 that ends it.
const LONGEST: usize = 65_535;

/// What writing the names would do: how many descriptions change, the first 20 of them, and the items left as they are.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamePlan {
    pub rows: usize,
    pub changes: usize,
    pub sample: Vec<BatchChange>,
    pub skipped: Vec<ImportSkipped>,
}

impl Session {
    /// What [`Session::name_in_text`] would do; changes nothing.
    pub fn name_in_text_plan(
        &self,
        list: &[Step],
        rows: &[usize],
        pattern: &str,
    ) -> Result<NamePlan> {
        Ok(self.name_edits_of(list, rows, pattern)?.0)
    }

    /// Writes the name of each item's enchant material at the end of its description, as `pattern` says: one undo step.
    /// A description that ends so already stays, and so does one that would be too long. Returns how many changed.
    pub fn name_in_text(&mut self, list: &[Step], rows: &[usize], pattern: &str) -> Result<usize> {
        let (plan, edits) = self.name_edits_of(list, rows, pattern)?;
        if !edits.is_empty() {
            self.commit(Edit::Group(edits))?;
        }
        Ok(plan.changes)
    }

    /// `old`, typed in the record editor's draft of an item with this enchant material, with the material's name at its
    /// end; changes nothing. Refused in words when [`Session::name_in_text`] would leave such an item as it is.
    pub fn name_in_draft(
        &self,
        list: &[Step],
        material: u64,
        old: &str,
        pattern: &str,
    ) -> Result<String> {
        let (_, names) = self.keys_and_names(list, pattern)?;
        self.named(old, material, &names, pattern)?
            .map_err(|stays| refuse(stays.one()))
    }

    /// The items' keys in their order, and each key's name.
    fn keys_and_names(
        &self,
        list: &[Step],
        pattern: &str,
    ) -> Result<(Vec<u64>, HashMap<u64, String>)> {
        self.require_editable()?;
        if !self.item_list(list) {
            return Err(refuse("only items have an enchant material"));
        }
        if !pattern.contains(NAME) {
            return Err(refuse(format!(
                "the pattern needs {NAME} where the name goes"
            )));
        }
        let keys = self.scalars_of(list, "key")?;
        let names = self.column_texts(list, &all(keys.len()), "name_text")?;
        let by_key = keys.iter().copied().zip(names).collect();
        Ok((keys, by_key))
    }

    /// One description with its material's name at the end, or why it stays.
    fn named(
        &self,
        old: &str,
        material: u64,
        names: &HashMap<u64, String>,
        pattern: &str,
    ) -> Result<std::result::Result<String, Stays>> {
        let Some(key) = key_of(Formula::MaterialId, &[material]) else {
            return Ok(Err(Stays::NoMaterial));
        };
        let name = names.get(&key).map_or("", |name| name.trim());
        if name.is_empty() {
            return Ok(Err(Stays::Nameless));
        }
        // Such a text shows as its bytes, which nothing can be written behind.
        if is_hex_form(old) || is_hex_form(name) {
            return Ok(Err(Stays::Unread));
        }
        let end = pattern.replace(NAME, name);
        let kept = without_old(old);
        if kept.at.is_none() && ends_so(old, end.trim_start()) {
            return Ok(Err(Stays::Done));
        }
        let (before, after) = kept.text.split_at(kept.at.unwrap_or(kept.text.len()));
        // An empty description takes it without the break or space before it.
        let new = if before.is_empty() {
            format!("{}{after}", end.trim_start())
        } else if end.starts_with(char::is_whitespace) || BREAKS.iter().any(|b| before.ends_with(b))
        {
            format!("{before}{end}{after}")
        } else {
            format!("{before}{}{end}{after}", kept.line_break)
        };
        if new == old {
            return Ok(Err(Stays::Done));
        }
        let size = parse_codepage(&new, self.code_page)?.len();
        Ok(if size > LONGEST {
            Err(Stays::Long)
        } else {
            Ok(new)
        })
    }

    fn name_edits_of(
        &self,
        list: &[Step],
        rows: &[usize],
        pattern: &str,
    ) -> Result<(NamePlan, Vec<Edit>)> {
        let (keys, names) = self.keys_and_names(list, pattern)?;
        let materials = self.scalars_of(list, "record20")?;
        let mut rows = rows.to_vec();
        rows.sort_unstable();
        rows.dedup();
        if let Some(row) = rows.iter().find(|&&row| row >= keys.len()) {
            return Err(refuse(format!("row {row} does not exist")));
        }
        let texts = self.column_texts(list, &rows, "description")?;
        let mut left = Stays::ALL.map(|stays| ImportSkipped::new(stays.many()));
        let mut plan = NamePlan {
            rows: rows.len(),
            changes: 0,
            sample: Vec::new(),
            skipped: Vec::new(),
        };
        let mut edits = Vec::new();
        for (&row, old) in rows.iter().zip(texts) {
            let item = format!("{}:{}", keys[row] >> 8, keys[row] & 0xFF);
            let named = self
                .named(&old, materials[row], &names, pattern)
                .map_err(|e| refuse(format!("item {item}: {e}")))?;
            let new = match named {
                Ok(new) => new,
                Err(stays) => {
                    left[stays as usize].add(item);
                    continue;
                }
            };
            let path = [
                list,
                &[Step::Index(row), Step::Field("description".to_owned())],
            ]
            .concat();
            edits.push(self.edit_for(&path, &new)?);
            if plan.sample.len() < SAMPLE_ROWS {
                plan.sample.push(BatchChange { row, old, new });
            }
        }
        plan.changes = edits.len();
        plan.skipped = left.into_iter().filter(|s| s.count > 0).collect();
        Ok((plan, edits))
    }
}

/// Why a description stays as it is, in the order a plan lists them.
#[derive(Clone, Copy)]
enum Stays {
    Long,
    NoMaterial,
    Nameless,
    Unread,
    Done,
}

impl Stays {
    const ALL: [Self; 5] = [
        Self::Long,
        Self::NoMaterial,
        Self::Nameless,
        Self::Unread,
        Self::Done,
    ];

    /// Said of many items.
    fn many(self) -> &'static str {
        match self {
            Self::Long => {
                "Items whose description would be too long (the game reads 65535 bytes at most)"
            }
            Self::NoMaterial => "Items without an enchant material",
            Self::Nameless => "Items whose material is not in the table or has no name",
            Self::Unread => {
                "Items whose description or material name cannot be read in this code page"
            }
            Self::Done => {
                "Items whose description ends so already (the name is there as a word of its own)"
            }
        }
    }

    /// Said of one item, at its description.
    fn one(self) -> &'static str {
        match self {
            Self::Long => "The description would be too long: the game reads 65535 bytes at most",
            Self::NoMaterial => "That number is no enchant material",
            Self::Nameless => "That material is not in the table, or has no name",
            Self::Unread => "The text cannot be read in this code page",
            Self::Done => "The name is there already",
        }
    }
}

/// What the client breaks a line at: real breaks, and a backslash with an n.
const BREAKS: [&str; 4] = ["\r\n", "\n", "\r", "\\n"];

/// A description without its old `[Enhancement: ...]` lines.
struct Kept {
    text: String,
    /// Where the first of them stood.
    at: Option<usize>,
    /// The break that was before it, else the one the text uses.
    line_break: &'static str,
}

/// `old` less every `[Enhancement: ...]`, in any letter case and spacing, with the colour code around it and the break
/// before it.
fn without_old(old: &str) -> Kept {
    const LABEL: &str = "[enhancement";
    let lower = old.to_ascii_lowercase(); // the same bytes long
    let typed = old.contains("\\n") && !old.contains('\n');
    let mut kept = Kept {
        text: String::with_capacity(old.len()),
        at: None,
        line_break: if typed { "\\n" } else { "\r\n" },
    };
    let (mut from, mut look) = (0, 0);
    while let Some(start) = lower[look..].find(LABEL).map(|i| look + i) {
        look = start + LABEL.len();
        let Some(name) = lower[look..].trim_start_matches(' ').strip_prefix(':') else {
            continue;
        };
        let Some(close) = name.find(']') else { break };
        if BREAKS.iter().any(|b| name[..close].contains(b)) {
            continue;
        }
        let mut end = old.len() - name.len() + close + 1;
        let mut before = &old[from..start];
        if let Some((text, _)) = before
            .trim_end_matches(' ')
            .strip_suffix('}')
            .and_then(|b| b.rsplit_once('{'))
            .filter(|(_, code)| code.strip_prefix('c').is_some_and(all_digits))
        {
            before = text;
            if lower[end..].starts_with("{/c}") {
                end += "{/c}".len();
            }
        }
        before = before.trim_end_matches(' ');
        let line_break = BREAKS.into_iter().find(|b| before.ends_with(b));
        kept.text.push_str(
            before
                .strip_suffix(line_break.unwrap_or(""))
                .unwrap_or(before),
        );
        if kept.at.is_none() {
            kept.at = Some(kept.text.len());
            kept.line_break = line_break.unwrap_or(kept.line_break);
        }
        (from, look) = (end, end);
    }
    kept.text.push_str(&old[from..]);
    kept
}

fn all_digits(code: &str) -> bool {
    code.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `old` ends in `end` with a border before it: `end`'s own sign, or one that is no letter or digit ("Slice" does
/// not end in the name "ice").
fn ends_so(old: &str, end: &str) -> bool {
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    old.strip_suffix(end)
        .is_some_and(|before| !letter(end.chars().next()) || !letter(before.chars().next_back()))
}

fn all(len: usize) -> Vec<usize> {
    (0..len).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::create_tests::{item, open, record};
    use super::*;
    use crate::sdata::envelope;
    use crate::sdata::item::{EP64_RECORD, ItemFile};
    use crate::tables::text::CodePage;

    const PATTERN: &str = " [{name}]";

    fn path(row: usize, field: &str) -> Vec<Step> {
        let mut path = items();
        path.extend([Step::Index(row), Step::Field(field.to_owned())]);
        path
    }

    fn items() -> Vec<Step> {
        vec![Step::Field("items".to_owned())]
    }

    /// 1:1 Short Sword (its material 30:1 Lapisia), 1:2 Axe (none), 30:1 Lapisia (30:9, not there).
    fn session() -> Session {
        let mut groups = vec![Vec::new(); 30];
        groups[0] = vec![
            item("Short Sword", record(1, 1, 5)),
            item("Axe", record(1, 2, 5)),
        ];
        groups[29] = vec![item("Lapisia", record(30, 1, 5))];
        let file = ItemFile {
            record: EP64_RECORD,
            groups,
        };
        let (mut s, ..) = open("Item.SData", &envelope::seal(&file.write()).unwrap());
        for (row, material) in [(0, "30001"), (1, "0"), (2, "30009")] {
            s.set(&path(row, "record20"), material).unwrap();
        }
        s.set(&path(0, "description"), "Sharp.").unwrap();
        s
    }

    fn texts(s: &Session) -> Vec<String> {
        s.column_texts(&items(), &[0, 1, 2], "description").unwrap()
    }

    #[test]
    fn the_materials_name_goes_to_the_end_once_and_one_undo_takes_it_back() {
        let mut s = session();
        let before = texts(&s);
        let plan = s.name_in_text_plan(&items(), &[2, 0, 1], PATTERN).unwrap();
        assert_eq!((plan.rows, plan.changes), (3, 1));
        assert_eq!(plan.sample[0].new, "Sharp. [Lapisia]");
        let left: Vec<_> = plan.skipped.iter().map(|s| s.items.join(" ")).collect();
        assert_eq!(left, ["1:2", "30:1"]);
        assert_eq!(texts(&s), before);

        assert_eq!(s.name_in_text(&items(), &[0, 1, 2], PATTERN).unwrap(), 1);
        assert_eq!(texts(&s)[0], "Sharp. [Lapisia]");
        // A second run adds nothing, and makes no undo step.
        assert_eq!(s.name_in_text(&items(), &[0, 1, 2], PATTERN).unwrap(), 0);
        s.undo().unwrap();
        assert_eq!(texts(&s), before);

        // A text that shows as bytes is left alone.
        s.set(&path(0, "description"), "#41 81").unwrap();
        let plan = s.name_in_text_plan(&items(), &[0], PATTERN).unwrap();
        assert_eq!((plan.changes, &*plan.skipped[0].items[0]), (0, "1:1"));

        // Also for an empty description, which takes no space first.
        s.set(&path(0, "description"), "").unwrap();
        assert_eq!(s.name_in_text(&items(), &[0], PATTERN).unwrap(), 1);
        assert_eq!(texts(&s)[0], "[Lapisia]");
        assert_eq!(s.name_in_text(&items(), &[0], PATTERN).unwrap(), 0);
    }

    /// The record editor's draft of one item, by the same rule: what is typed there, not what the table holds.
    #[test]
    fn one_typed_text_gets_the_name_as_many_do_or_says_why_not() {
        let mut s = session();
        let one = |s: &Session, material, old: &str| {
            s.name_in_draft(&items(), material, old, PATTERN)
                .map_err(|e| e.to_string())
        };
        assert_eq!(one(&s, 30_001, "Typed.").unwrap(), "Typed. [Lapisia]");
        assert_eq!(one(&s, 30_001, "").unwrap(), "[Lapisia]");
        assert_eq!(texts(&s)[0], "Sharp.");
        let long = "x".repeat(LONGEST + 1 - " [Lapisia]".len());
        for (material, old, why) in [
            (0, "", "no enchant material"),
            (30_009, "", "not in the table"),
            (30_001, "Old[Lapisia]", "there already"),
            (30_001, "#41 81", "code page"),
            (30_001, &long, "65535 bytes"),
            (30_001, "\u{ac00}", "cannot hold"),
        ] {
            let said = one(&s, material, old).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        assert!(s.name_in_draft(&items(), 30_001, "", "x").is_err());
        // Counted as the bytes written: a Korean letter is two.
        s.code_page = CodePage::from_label("euc-kr").unwrap();
        let wide = "\u{ac00}".repeat(LONGEST / 2);
        assert!(one(&s, 30_001, &wide).unwrap_err().contains("65535 bytes"));
        s.set(&path(2, "name_text"), "").unwrap();
        assert!(one(&s, 30_001, "").unwrap_err().contains("has no name"));
    }

    /// The studio's own pattern (namePattern.ts): what shStudio writes, the client's colour code and all.
    #[test]
    fn a_pattern_without_a_space_first_goes_on_a_line_of_its_own() {
        const COLOURED: &str = "{c5}[Enhancement: {name}]{/c}";
        let s = session();
        let one = |old: &str| s.name_in_draft(&items(), 30_001, old, COLOURED);
        let line = "{c5}[Enhancement: Lapisia]{/c}";
        assert_eq!(one("Sharp.").unwrap(), format!("Sharp.\r\n{line}"));
        assert_eq!(one("Sharp.\r\n").unwrap(), format!("Sharp.\r\n{line}"));
        assert_eq!(one("").unwrap(), line);
        // Also when a text area made the break \n.
        for there in [format!("Sharp.\r\n{line}"), format!("Sharp.\n{line}")] {
            assert!(
                one(&there)
                    .unwrap_err()
                    .to_string()
                    .contains("there already")
            );
        }
    }

    /// What shStudio or an earlier run wrote, also of another material: replaced where it stands, never doubled.
    #[test]
    fn an_old_enhancement_line_is_replaced_where_it_stands() {
        const COLOURED: &str = "{c5}[Enhancement: {name}]{/c}";
        let mut s = session();
        let one = |s: &Session, old: &str, pattern: &str| {
            s.name_in_draft(&items(), 30_001, old, pattern)
                .map_err(|e| e.to_string())
        };
        let line = "{c5}[Enhancement: Lapisia]{/c}";
        for (old, new) in [
            // A real item: no space after the colon, and the break typed as a backslash and an n.
            (
                r"Sharp.\n{c5}[Enhancement:Lapisia]{/c}".to_owned(),
                format!(r"Sharp.\n{line}"),
            ),
            // Doubled by an earlier version of the studio.
            (
                format!("Sharp.\\n{{c5}}[Enhancement:Lapisia]{{/c}}\n{line}"),
                format!(r"Sharp.\n{line}"),
            ),
            (
                "Sharp.\r\n{c5}[ENHANCEMENT : Old Powder]{/c}\r\nFrom a boss.".to_owned(),
                format!("Sharp.\r\n{line}\r\nFrom a boss."),
            ),
            (
                "Sharp. [Enhancement: X]".to_owned(),
                format!("Sharp.\r\n{line}"),
            ),
            (
                "[Enhancement: X]\nSharp.".to_owned(),
                format!("{line}\nSharp."),
            ),
            // A text that breaks its lines with a typed \n goes on so.
            (r"Sharp.\nOld.".to_owned(), format!(r"Sharp.\nOld.\n{line}")),
            // Not such a line: it stays.
            (
                "[Enhancement: open\nSharp] {c5}[Enhancements]{/c}".to_owned(),
                format!("[Enhancement: open\nSharp] {{c5}}[Enhancements]{{/c}}\r\n{line}"),
            ),
        ] {
            assert_eq!(one(&s, &old, COLOURED).unwrap(), new, "{old}");
            let again = one(&s, &new, COLOURED).unwrap_err();
            assert!(again.contains("there already"), "{again}");
        }
        // Another colour or pattern takes the old one's place too; a colour around more than the name is left whole.
        assert_eq!(
            one(&s, "Sharp.\n{c5}[Enhancement: X]{/c}", PATTERN).unwrap(),
            "Sharp. [Lapisia]"
        );
        assert_eq!(
            one(&s, "{c5}Sharp. [Enhancement: X]{/c}", PATTERN).unwrap(),
            "{c5}Sharp. [Lapisia]{/c}"
        );
        // Many items by the same rule.
        s.set(&path(0, "description"), r"Sharp.\n[Enhancement:X]")
            .unwrap();
        assert_eq!(s.name_in_text(&items(), &[0], COLOURED).unwrap(), 1);
        assert_eq!(texts(&s)[0], format!(r"Sharp.\n{line}"));
        assert_eq!(s.name_in_text(&items(), &[0], COLOURED).unwrap(), 0);
    }

    /// A pattern without a border of its own: only a word by itself is the name.
    #[test]
    fn a_word_that_only_ends_in_the_name_is_not_the_name() {
        let mut s = session();
        for (text, changes) in [
            ("OldLapisia", 1),
            ("Old Lapisia", 0),
            ("Lapisia", 0),
            ("Old.", 1),
            ("Old.Lapisia", 0),
        ] {
            s.set(&path(0, "description"), text).unwrap();
            let plan = s.name_in_text_plan(&items(), &[0], NAME).unwrap();
            assert_eq!(plan.changes, changes, "{text}");
            if changes == 0 {
                let reason = plan.skipped[0].reason;
                assert!(reason.contains("as a word of its own"), "{reason}");
            }
        }
        // The pattern's own bracket is a border.
        s.set(&path(0, "description"), "Old[Lapisia]").unwrap();
        let plan = s.name_in_text_plan(&items(), &[0], PATTERN).unwrap();
        assert_eq!(plan.changes, 0);
    }

    #[test]
    fn a_text_too_long_is_left_out_and_named_and_the_others_are_written() {
        let mut s = session();
        s.set(&path(1, "record20"), "30001").unwrap();
        let long = "x".repeat(LONGEST + 1 - " [Lapisia]".len());
        s.set(&path(0, "description"), &long).unwrap();
        let plan = s.name_in_text_plan(&items(), &[0, 1], PATTERN).unwrap();
        assert_eq!((plan.changes, plan.sample[0].row), (1, 1));
        assert!(plan.skipped[0].reason.contains("65535 bytes"));
        assert_eq!(plan.skipped[0].items, ["1:1"]);
        assert_eq!(s.name_in_text(&items(), &[0, 1], PATTERN).unwrap(), 1);
        assert_eq!(texts(&s)[0], long);
    }

    #[test]
    fn the_longest_text_fits_and_a_pattern_without_the_name_and_other_rows_are_refused() {
        let mut s = session();
        let long = "x".repeat(LONGEST - " [Lapisia]".len());
        s.set(&path(0, "description"), &long).unwrap();
        assert_eq!(s.name_in_text(&items(), &[0], PATTERN).unwrap(), 1);
        s.undo().unwrap();
        for (rows, pattern, why) in [
            (&[0][..], " [name]", "the pattern needs {name}"),
            (&[9], PATTERN, "row 9 does not exist"),
        ] {
            let planned = s.name_in_text_plan(&items(), rows, pattern);
            let planned = planned.unwrap_err().to_string();
            assert!(planned.contains(why), "{planned}");
            let refused = s.name_in_text(&items(), rows, pattern).unwrap_err();
            assert_eq!(refused.to_string(), planned);
        }
        assert_eq!(texts(&s)[0], long);
    }
}
