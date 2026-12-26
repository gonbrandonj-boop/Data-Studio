//! Lists as CSV or TSV files: an import plan that says what a file would change (and changes nothing), the import
//! itself (all or nothing, one undo step; it updates existing rows, matched by `#` or the list's identity field, and
//! adds the others only when asked, transfer_add.rs),
//! and the export of chosen rows and columns.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::iter::once;

use serde::{Deserialize, Serialize};

use super::block::typed;
use super::records::{is_header_row, uneven};
use super::transfer_add::{NewLine, NewLines};
use super::{
    CellKind, Edit, Identity, LabelSource, Result, Session, Span, Step, escape_tsv, refuse,
    unescape_tsv,
};
use crate::error::FormatError;
use crate::tables::clipboard::{csv_records, format_csv};
use crate::tables::server_map::is_map;

/// A file's format: TSV keeps the studio's backslash escapes (`\t \n \r \\`), CSV uses RFC 4180 quoting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TableFormat {
    Tsv,
    Csv,
}

/// One column of the file: its name (the header cell, or `column N`), the list column it goes to (`#` or a key), and
/// why it is not imported, when it is not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportColumn {
    pub source: String,
    pub target: Option<String>,
    pub note: Option<String>,
}

/// A line of the file that cannot be imported: its 1-based file line (a quoted record spanning lines counts at its
/// first) and the whole message, line included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProblem {
    pub line: usize,
    pub message: String,
}

/// What an import leaves as it is, or adds, for one `reason`: how many, and the first 200 of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSkipped {
    pub reason: &'static str,
    pub count: usize,
    pub items: Vec<String>,
}

impl ImportSkipped {
    pub fn new(reason: &'static str) -> Self {
        Self {
            reason,
            count: 0,
            items: Vec::new(),
        }
    }

    pub fn add(&mut self, item: String) {
        self.count += 1;
        if self.items.len() < MAX_PROBLEMS {
            self.items.push(item);
        }
    }
}

/// What importing a file would do. `key` is what rows are matched by (`#` or the identity field); `rows` counts the
/// data rows, `changes` the cells whose text would change; at most 200 problems are listed (`more_problems` counts
/// the rest); `added` counts the new rows and `added_keys` names them; `skipped` is what a language file leaves as it is
/// and what there is to know of new rows, which refuses nothing; `sample` holds the first 20 data rows as read. `token` names the table's revision and the file's text the plan was made from:
/// [`Session::import_previewed`] applies only while both are unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub header: bool,
    pub columns: Vec<ImportColumn>,
    pub key: Option<String>,
    pub rows: usize,
    pub changes: usize,
    pub added: usize,
    #[serde(skip)]
    pub added_keys: Vec<String>,
    /// How many of `added_keys` the server has already (the studio fills it): the user says yes to them before Apply.
    pub taken: usize,
    pub problems: Vec<ImportProblem>,
    pub more_problems: usize,
    pub skipped: Vec<ImportSkipped>,
    pub sample: Vec<Vec<String>>,
    pub token: String,
    /// For a language file: the code page its texts were read in (`sample` shows them in it). `None` for a file of
    /// rows, which is text already.
    pub code_page: Option<String>,
    /// Whether that page is a guess: nobody chose one for the file, and its own texts do not settle one, or settle
    /// one in which some of them look written in another. The sample then shows whether they read right.
    pub page_unsure: bool,
}

pub(super) const STALE: &str =
    "The file, the table or the import choices changed since the preview; preview again";
const MAX_PROBLEMS: usize = 200;
pub(super) const SAMPLE_ROWS: usize = 20;

fn is_list(kind: &str) -> bool {
    matches!(kind, "tables" | "structs" | "scalars" | "strings")
}

/// The file's rows with their 1-based file lines, and the line of a CSV quote never closed: CSV through
/// [`csv_records`], TSV split at line breaks (CRLF, LF or a lone CR) and tabs with the studio's escapes undone.
fn read_rows(text: &str, format: TableFormat) -> (Vec<(usize, Vec<String>)>, Option<usize>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match format {
        TableFormat::Csv => csv_records(text),
        TableFormat::Tsv => (
            text.replace("\r\n", "\n")
                .split_terminator(['\n', '\r'])
                .enumerate()
                .map(|(i, l)| (i + 1, l.split('\t').map(unescape_tsv).collect()))
                .collect(),
            None,
        ),
    }
}

impl ImportPlan {
    pub(super) fn problem(&mut self, line: usize, message: String) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(ImportProblem { line, message });
        } else {
            self.more_problems += 1;
        }
    }
}

/// Why `plan` is not imported: its first problem and how many more there are.
pub(super) fn refusal(plan: &ImportPlan) -> Option<FormatError> {
    let first = plan.problems.first()?;
    let more = plan.problems.len() - 1 + plan.more_problems;
    Some(refuse(match more {
        0 => first.message.clone(),
        n => format!(
            "{} (and {n} more problem{})",
            first.message,
            if n == 1 { "" } else { "s" }
        ),
    }))
}

/// The name of the row a line adds: its key (or its number, empty for the next) when the table has no such row. `numbers`:
/// the key is a number, so 0258 is 258; a text stays as typed, compared as the matcher compares it.
fn new_name(
    cells: &[String],
    by_row: Option<usize>,
    by_key: Option<usize>,
    numbers: bool,
    known: &HashSet<&str>,
    len: usize,
) -> Option<String> {
    let number = by_row.map(|at| cells[at].trim());
    let past = |n: &str| n.is_empty() || n.parse::<usize>().is_ok_and(|n| n >= len);
    if !number.is_none_or(past) {
        return None;
    }
    let Some(at) = by_key else {
        return number.map(str::to_owned);
    };
    let key = cells[at].trim();
    let number = key.parse::<u64>().ok().filter(|_| numbers);
    let plain = number.map_or(key.to_owned(), |n| n.to_string());
    (!known.contains(key) && !known.contains(plain.as_str())).then_some(plain)
}

/// How a line finds its row: by the `#` cell, or by the identity field's cell (`field` and the rows holding each value).
enum Match<'a> {
    Row(usize),
    Key(usize, &'a str, HashMap<&'a str, Vec<usize>>),
}

impl Session {
    /// What importing `text` into the list at `list` would change; changes nothing. `header: None` detects a header
    /// row ([`is_header_row`] over `#` and the column keys). Without `mapping`, a header maps columns by name (`#` and
    /// keys, case aside) and no header maps nothing; a `mapping` names one entry per file column (`#`, a key or
    /// `None`). Lists, records, read-only columns and the fields that identify a row are never written (the last are
    /// compared with the matched row instead). Problems name their file line.
    pub fn import_plan(
        &self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
    ) -> Result<ImportPlan> {
        Ok(self
            .plan_import(list, text, format, header, mapping, false)?
            .0)
    }

    /// Imports `text` as [`Session::import_plan`] plans it: any problem refuses the whole file with the first one and
    /// the count; otherwise one undo step. Returns the cells changed.
    pub fn import_apply(
        &mut self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
    ) -> Result<usize> {
        let (plan, edits, _) = self.plan_import(list, text, format, header, mapping, false)?;
        self.apply_plan(&plan, edits)
    }

    /// The edits of `plan` as one undo step, or its first problem and the count. Returns the cells changed.
    pub(super) fn apply_plan(&mut self, plan: &ImportPlan, edits: Vec<Edit>) -> Result<usize> {
        if let Some(why) = refusal(plan) {
            return Err(why);
        }
        let count = edits.len();
        if count > 0 {
            self.commit(Edit::Group(edits))?;
        }
        Ok(count)
    }

    /// [`Session::import_apply`] of the plan the user previewed: refused, changing nothing, unless `token` (that
    /// plan's [`ImportPlan::token`]) still names this table's revision and this file text.
    pub fn import_previewed(
        &mut self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
        token: &str,
    ) -> Result<usize> {
        if token != self.import_token(list, text, format, header, mapping, false) {
            return Err(refuse(STALE));
        }
        self.import_apply(list, text, format, header, mapping)
    }

    /// The revision and a digest of everything a plan is made from: the file text, the list, the format, the header
    /// flag, the column mapping, whether rows are added and the code page. `DefaultHasher` is stable within one process, where plan and apply
    /// both run.
    pub(super) fn import_token(
        &self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
        add: bool,
    ) -> String {
        self.token_of(
            text.as_bytes(),
            &format!("{list:?}|{format:?}|{header:?}|{mapping:?}|{add}"),
        )
    }

    pub(super) fn token_of(&self, file: &[u8], choices: &str) -> String {
        let mut h = DefaultHasher::new();
        h.write(file);
        h.write_usize(file.len());
        h.write(format!("{choices}|{}", self.code_page.label()).as_bytes());
        format!("{}-{:016x}", self.revision, h.finish())
    }

    /// The plan and the edits it would make; with `add`, the lines of no row are given back instead of refused.
    pub(super) fn plan_import(
        &self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
        add: bool,
    ) -> Result<(ImportPlan, Vec<Edit>, Option<NewLines>)> {
        self.require_editable()?;
        let view = self.view_sorted(list, 0, usize::MAX, "", &[], None)?;
        if !is_list(view.kind) {
            return Err(refuse("only lists import"));
        }
        let (mut records, open_quote) = read_rows(text, format);
        let Some((first_line, first)) = records.first() else {
            return Err(refuse("the file holds no rows"));
        };
        let (first_line, first) = (*first_line, &first.clone());
        // A target is an index into these: 0 is `#`, k is column k - 1.
        let keys: Vec<&str> = once("#")
            .chain(view.columns.iter().map(|c| c.key.as_str()))
            .collect();
        let asked = header;
        let header = header.unwrap_or_else(|| is_header_row(first, &keys));
        let width = first.len();
        let find = |name: &str| {
            keys.iter()
                .position(|k| k.eq_ignore_ascii_case(name.trim()))
        };
        let targets: Vec<Option<usize>> = match mapping {
            Some(m) if m.len() != width => {
                return Err(refuse(format!(
                    "the mapping names {} columns, the file has {width}",
                    m.len()
                )));
            }
            Some(m) => m
                .iter()
                .map(|t| {
                    t.as_deref()
                        .map(|name| {
                            find(name).ok_or_else(|| {
                                refuse(format!("{name} is not a column of this list"))
                            })
                        })
                        .transpose()
                })
                .collect::<Result<_>>()?,
            None if header => first.iter().map(|h| find(h)).collect(),
            None => vec![None; width],
        };
        let wider = header && self.of_wider_monsters(first, &view.columns);
        let mut cut = Vec::new();
        if wider {
            let lines = records.iter_mut().skip(1).map(|r| &mut r.1);
            cut = self.cut_monsters(first, &view.columns, lines);
        }
        let data = &records[usize::from(header)..];
        let mut plan = ImportPlan {
            header,
            columns: Vec::new(),
            key: None,
            rows: data.len(),
            changes: 0,
            added: 0,
            added_keys: Vec::new(),
            taken: 0,
            problems: Vec::new(),
            more_problems: 0,
            skipped: Vec::new(),
            sample: data
                .iter()
                .take(SAMPLE_ROWS)
                .map(|(_, r)| r.clone())
                .collect(),
            token: self.import_token(list, text, format, asked, mapping, add),
            code_page: None,
            page_unsure: false,
        };
        if let Some(line) = open_quote {
            plan.problem(
                line,
                format!("line {line}: a quote opened here is never closed"),
            );
        }
        let protected = self.protected_fields(list);
        // (file column, list column): values written, and identifying values compared with the row.
        let (mut writes, mut checks) = (Vec::new(), Vec::new());
        for (i, &target) in targets.iter().enumerate() {
            let note = match target {
                None if mapping.is_some() => None,
                None if header => Some("not in this list"),
                None => Some("no header: choose a column"),
                Some(0) => None,
                Some(k) if wider && self.shown_colour(&view.columns[k - 1]) => Some("read-only"),
                Some(k) => {
                    let c = &view.columns[k - 1];
                    if c.kind == CellKind::List {
                        Some("a list: not imported")
                    } else if matches!(c.kind, CellKind::Record | CellKind::Struct) {
                        Some("a record: not imported")
                    } else if !typed(c.kind) {
                        Some("read-only")
                    } else if protected.contains(&c.key.as_str()) {
                        checks.push((i, k - 1));
                        Some("identifies the row: never written")
                    } else if !c.editable {
                        // Another value than the row's is refused, not skipped.
                        if self.locked_note(list, &c.key).is_some() {
                            writes.push((i, k - 1));
                        }
                        Some("read-only")
                    } else {
                        writes.push((i, k - 1));
                        (cut.iter().any(|c| c == first[i].trim()))
                            .then_some("only the low byte fits")
                    }
                }
            };
            plan.columns.push(ImportColumn {
                source: if header {
                    first[i].trim().to_owned()
                } else {
                    format!("column {}", i + 1)
                },
                target: target.map(|k| keys[k].to_owned()),
                note: note.map(str::to_owned),
            });
            if let Some(k) = target.filter(|k| targets[..i].contains(&Some(*k))) {
                plan.problem(1, format!("line 1: two columns go to {}", keys[k]));
            }
        }
        let identity = self.identity_field(list);
        let by_key = identity.and_then(|field| {
            let ci = view.columns.iter().position(|c| c.key == field)?;
            let at = targets.iter().position(|&t| t == Some(ci + 1))?;
            Some((at, ci, field))
        });
        let together = self.together(list);
        let has = |field: &str| targets.iter().flatten().any(|&t| keys[t] == field);
        let guarded = together.iter().all(|field| has(field));
        let free = match self.list_policy(list) {
            (_, Some(identity)) => identity == Identity::Free,
            // A list in a row of a server map has no rule of its own, and its lines do not say which row they are either.
            (growable, None) => growable && self.rules.is_some_and(|r| is_map(r.schema_id)),
        };
        let by_row = targets.iter().position(|&t| t == Some(0));
        let matcher = match (by_row, by_key) {
            // In a list found by its identity field, that column (compared with each row) guards a `#` gone stale.
            (Some(at), Some(_)) => Match::Row(at),
            (Some(at), None) if identity.is_none() && guarded && !free => Match::Row(at),
            (None, Some((at, ci, field))) => {
                let mut rows: HashMap<&str, Vec<usize>> = HashMap::new();
                for (p, row) in view.rows.iter().enumerate() {
                    rows.entry(row.cells[ci].text.trim()).or_default().push(p);
                }
                Match::Key(at, field, rows)
            }
            (by_row, None) => {
                let why = match (by_row, identity) {
                    _ if free => "rows may have moved since the export: select the rows here and use Paste records over"
                        .to_owned(),
                    (Some(_), Some(f)) => {
                        format!("add the {f} column: rows may have moved since the export")
                    }
                    (Some(_), None) => format!(
                        "add the {} columns: rows may have moved since the export",
                        together.join(" and ")
                    ),
                    _ => {
                        let or = identity.map(|f| format!(" or {f}")).unwrap_or_default();
                        format!("map the # column{or} so rows can be matched")
                    }
                };
                plan.problem(1, format!("line 1: {why}"));
                return Ok((plan, Vec::new(), None));
            }
        };
        plan.key = Some(match &matcher {
            Match::Row(_) => "#".to_owned(),
            Match::Key(_, field, _) => (*field).to_owned(),
        });
        let first_name = if header {
            "the header".to_owned()
        } else {
            format!("line {first_line}")
        };
        let key_column = by_key.map(|(_, ci, _)| ci);
        let known: HashSet<&str> = match key_column {
            Some(ci) if add => view.rows.iter().map(|r| r.cells[ci].text.trim()).collect(),
            _ => HashSet::new(),
        };
        let numbers = key_column.is_some_and(|ci| view.columns[ci].kind == CellKind::Integer);
        let (mut new, mut added_by) = (Vec::new(), HashMap::new());
        let mut set_by: HashMap<usize, usize> = HashMap::new();
        let mut edits = Vec::new();
        for (line, cells) in data {
            let line = *line;
            if let Some(why) = uneven(line, cells, width, &first_name) {
                plan.problem(line, why);
                continue;
            }
            let key_at = by_key.map(|(at, ..)| at);
            let len = view.rows.len();
            if add && let Some(name) = new_name(cells, by_row, key_at, numbers, &known, len) {
                if !name.is_empty()
                    && let Some(before) = added_by.insert(name.clone(), line)
                {
                    plan.problem(
                        line,
                        format!("line {line}: {name} is already added by line {before}"),
                    );
                    continue;
                }
                let cells = cells.clone();
                new.push(NewLine { line, name, cells });
                continue;
            }
            let found = match &matcher {
                Match::Row(at) => match cells[*at].trim().parse::<usize>() {
                    Err(_) => Err("# must be a row number".to_owned()),
                    Ok(n) => view
                        .rows
                        .get(n)
                        .filter(|r| r.index == n)
                        .map(|_| (n, format!("row {n}")))
                        .ok_or_else(|| format!("no row {n}")),
                },
                Match::Key(at, field, rows) => {
                    let v = cells[*at].trim();
                    match rows.get(v).map(Vec::as_slice) {
                        None | Some([]) => Err(format!("no row has {field} {v}")),
                        Some([p]) => Ok((*p, format!("the row with {field} {v}"))),
                        Some(many) => Err(format!(
                            "{} rows have {field} {v}: map the # column",
                            many.len()
                        )),
                    }
                }
            };
            let (p, who) = match found {
                Ok(found) => found,
                Err(why) => {
                    plan.problem(line, format!("line {line}: {why}"));
                    continue;
                }
            };
            if let Some(before) = set_by.get(&p) {
                plan.problem(
                    line,
                    format!("line {line}: {who} is already set by line {before}"),
                );
                continue;
            }
            set_by.insert(p, line);
            let row = &view.rows[p];
            let differs = checks
                .iter()
                .find(|&&(i, ci)| cells[i].trim() != row.cells[ci].text.trim());
            if let Some(&(i, ci)) = differs {
                plan.problem(
                    line,
                    format!(
                        "line {line}: {who} has {} {}, not {}",
                        view.columns[ci].key,
                        row.cells[ci].text,
                        cells[i].trim()
                    ),
                );
                continue;
            }
            for &(i, ci) in &writes {
                match self.cell_edit(list, &view.columns, row, ci, &cells[i]) {
                    Ok(edit) => edits.extend(edit),
                    Err(why) => plan.problem(
                        line,
                        format!("line {line}, {}: {why}", view.columns[ci].key),
                    ),
                }
            }
        }
        plan.changes = edits.len();
        let new = (!new.is_empty()).then_some(NewLines {
            columns: view.columns,
            writes,
            checks,
            key: key_column,
            lines: new,
        });
        Ok((plan, edits, new))
    }

    /// The view's rows as a file: a header of `#` and the column keys (`columns` in display order; empty: schema
    /// order), then the rows at `spans` (or every row of the view) in view order. TSV as [`Session::export_tsv`]
    /// writes it, CSV through [`format_csv`]; nested values as their summary. Returns the text and the rows written.
    #[allow(clippy::too_many_arguments)] // the view (list, filter, sort, labels) plus what to write
    pub fn export_rows(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        columns: &[usize],
        spans: Option<&[Span]>,
        format: TableFormat,
    ) -> Result<(String, usize)> {
        let view = match spans {
            Some(spans) => self.span_view(list, filter, sort, labels, spans)?,
            None => self.view_sorted(list, 0, usize::MAX, filter, sort, labels)?,
        };
        if !is_list(view.kind) {
            return Err(refuse("only lists export"));
        }
        let mut cols: Vec<usize> = if columns.is_empty() {
            (0..view.columns.len()).collect()
        } else {
            columns.to_vec()
        };
        if let Some(c) = cols.iter().find(|&&c| c >= view.columns.len()) {
            return Err(refuse(format!(
                "the list has {} columns, not {}",
                view.columns.len(),
                c + 1
            )));
        }
        // The identifying columns always go out beside `#`, or the file's own import would be refused.
        let fields = self.identity_field(list).into_iter();
        for field in fields.chain(self.together(list).iter().copied()).rev() {
            if let Some(at) = view.columns.iter().position(|c| c.key == field)
                && !cols.contains(&at)
            {
                cols.insert(0, at);
            }
        }
        let lines: Vec<Vec<String>> = once(
            once("#".to_owned())
                .chain(cols.iter().map(|&c| view.columns[c].key.clone()))
                .collect(),
        )
        .chain(view.rows.iter().map(|r| {
            once(r.index.to_string())
                .chain(cols.iter().map(|&c| r.cells[c].text.clone()))
                .collect()
        }))
        .collect();
        let text = match format {
            TableFormat::Csv => format_csv(&lines),
            TableFormat::Tsv => lines
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|c| escape_tsv(c))
                        .collect::<Vec<_>>()
                        .join("\t")
                        + "\n"
                })
                .collect(),
        };
        Ok((text, view.rows.len()))
    }
}
