//! Every field of every table, in every format it is written in: each one typed into alone, saved and read again.
//!
//! The fields are those the grid shows of a row ([`Session::view`]), walked into every list, record and struct, so a
//! field counts here as it is typed into in the window. A field is **stored** when the file takes the value; it has
//! **no place** when the save is refused; it is **shown only** when the table does not let it be typed into. Of each
//! value that is stored this is checked: typing it changed no other value of the table but one it shares its bytes
//! with, or one that is only shown; the file, read again, holds what the table held; and the file's bytes changed
//! in no more places than the value has bytes. So no other value, and no byte the studio has no name for, changes with it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use super::*;
use crate::tables::session::CellKind;
use cases::Case;

mod cases;
mod document;
mod real;
mod sheet;
mod steps;

/// A cell of the grid that is a value: where it is, and what it holds.
#[derive(Debug, Clone)]
struct Leaf {
    path: Vec<Step>,
    /// The field's name without the rows it is in: `items.required_level`, `quests.results.response`.
    name: String,
    kind: CellKind,
    /// The column's type as the grid says it: `ushort`, `[ubyte]`, `string`.
    ty: String,
    text: String,
    /// Why it cannot be typed into, when it cannot.
    shown_only: Option<String>,
    /// It is part of what its row is found by: the row may move when it changes.
    identity: bool,
    /// The value it is held in: two cells of one holder are one value in the file (an item's type and its key).
    holder: String,
    /// A list whose length the file fixes.
    fixed: bool,
}

/// The values of an item that are the same bytes of its record under two names: its key, type, type id and item
/// number with the record's own copy of them; `stroke`, the first byte of `record18` (`EP64_SLOTS` in
/// `studio-document/src/sdata/item.rs`); its name as text and as bytes. One typed into moves the others of its
/// group, and nothing else may.
const TOGETHER: [&[&str]; 3] = [
    &["key", "type", "type_id", "item_id", "record08", "record09"],
    &["stroke", "record18"],
    &["name", "name_text"],
];
/// An item's whole record as its bytes: every value the record holds is in it.
const ITEM_RECORD: &str = "items.fixed_record[]";

/// Whether a change of `typed` may change `other` with it: they are one value in the file, or `other` is only shown.
fn moves(typed: &Leaf, other: &Leaf) -> bool {
    let item = |leaf: &Leaf| leaf.name.strip_prefix("items.").map(str::to_owned);
    let one_record = || {
        let (Some(a), Some(b)) = (item(typed), item(other)) else {
            return false;
        };
        let record = typed.name == ITEM_RECORD || other.name == ITEM_RECORD;
        let group = TOGETHER
            .iter()
            .any(|g| g.contains(&&*a) && g.contains(&&*b));
        typed.path[..2] == other.path[..2] && (record || group)
    };
    other.holder == typed.holder || other.shown_only.is_some() || one_record()
}

/// The row of a list that is typed into: the second, where there is one.
fn chosen(len: usize) -> Option<usize> {
    len.checked_sub(1).map(|last| last.min(1))
}

fn joined(of: &str, name: &str) -> String {
    match of.is_empty() {
        true => name.to_owned(),
        false => format!("{of}.{name}"),
    }
}

/// The values of a table as the grid shows them.
struct Walk<'a> {
    session: &'a Session,
    /// Every row of every list, not only the one that is typed into.
    every_row: bool,
    out: Vec<Leaf>,
    wrong: Vec<String>,
}

impl Walk<'_> {
    /// The values under `path`; `inherit` is the holder of the cell that is opened, which the numbers and texts of a
    /// plain list keep (they are parts of that one cell).
    fn under(&mut self, path: &[Step], of: &str, inherit: Option<&str>) {
        let view = match self.session.view(path, 0, usize::MAX, "", None, None) {
            Ok(view) => view,
            Err(e) => return self.wrong.push(format!("{of}: not shown: {e}")),
        };
        let record = matches!(view.kind, "record" | "struct");
        let inherit = inherit.filter(|_| !record && !matches!(view.kind, "tables" | "structs"));
        let rows: Vec<usize> = match record || self.every_row {
            true => (0..view.rows.len()).collect(),
            false => chosen(view.rows.len()).into_iter().collect(),
        };
        for row in rows {
            let row = &view.rows[row];
            let here = [path, std::slice::from_ref(&row.step)].concat();
            for (column, cell) in view.columns.iter().zip(&row.cells) {
                let mut at = here.clone();
                at.extend(column.step.clone());
                // A record's rows are its fields; a list's rows are numbered, and the column is the field.
                let key = if record { &row.label } else { &column.key };
                let name = match record || column.step.is_some() {
                    true => joined(of, key),
                    false => format!("{of}[]"),
                };
                let one = view.one_number.contains(&key.as_str());
                let holder = match inherit {
                    Some(held) => held.to_owned(),
                    None if one => format!("{here:?} one number"),
                    None => format!("{here:?} {}", column.part_of.unwrap_or(key)),
                };
                if matches!(
                    cell.kind,
                    CellKind::List | CellKind::Record | CellKind::Struct
                ) {
                    self.under(&at, &name, Some(&holder));
                    continue;
                }
                let why = match column.note.is_empty() {
                    true => "the table shows it and takes no other value".to_owned(),
                    false => column.note.clone(),
                };
                let shown = !cell.editable || !column.editable || cell.kind == CellKind::Fixed;
                self.out.push(Leaf {
                    path: at,
                    name,
                    kind: cell.kind,
                    ty: column.ty.clone(),
                    text: cell.text.clone(),
                    shown_only: shown.then_some(why),
                    identity: one || view.protected_fields.contains(&key.as_str()),
                    holder,
                    fixed: column.fixed_len.is_some(),
                });
            }
        }
    }
}

/// The values of `session`: one row of each list, or every row.
fn leaves(session: &Session, every_row: bool, wrong: &mut Vec<String>) -> Vec<Leaf> {
    let mut walk = Walk {
        session,
        every_row,
        out: Vec::new(),
        wrong: Vec::new(),
    };
    walk.under(&[], "", None);
    wrong.append(&mut walk.wrong);
    walk.out
}

/// Every value of `session` by its place.
fn held(session: &Session, wrong: &mut Vec<String>) -> BTreeMap<String, Leaf> {
    let all = leaves(session, true, wrong).into_iter();
    all.map(|leaf| (format!("{:?}", leaf.path), leaf)).collect()
}

/// What became of a field that was typed into.
#[derive(Debug, Clone, PartialEq)]
enum Fate {
    /// `limit`: why a value that fills its type was not taken, when only smaller ones were.
    Stored {
        limit: Option<String>,
    },
    /// The row is found by it, and the values tried were refused: why the likeliest was.
    FoundBy(String),
    NoPlace(String),
    ShownOnly(String),
}

impl Fate {
    fn word(&self) -> &'static str {
        match self {
            Self::Stored { limit: None } => "stored",
            Self::Stored { limit: Some(_) } => "stored, within a limit",
            Self::FoundBy(_) => "found by it",
            Self::NoPlace(_) => "no place",
            Self::ShownOnly(_) => "shown only",
        }
    }

    fn why(&self) -> &str {
        match self {
            Self::Stored { limit } => limit.as_deref().unwrap_or(""),
            Self::FoundBy(why) | Self::NoPlace(why) | Self::ShownOnly(why) => why,
        }
    }
}

/// The bytes of a number of the type the grid names; a record's own fields are shown without their type.
fn width(ty: &str) -> usize {
    match ty.trim_matches(['[', ']']) {
        "bool" | "byte" | "ubyte" => 1,
        "short" | "ushort" => 2,
        "int" | "uint" | "float" => 4,
        _ => 8,
    }
}

/// A number that has `byte` in each of its `size` bytes.
fn wide(size: usize, byte: u64) -> String {
    (0..size).fold(0u64, |v, i| v | byte << (8 * i)).to_string()
}

/// The values to type into a cell, each with whether it fills the cell's type: for a number two that differ from each
/// other in every byte and then smaller ones, for a text two of its own length.
fn values(leaf: &Leaf) -> Vec<(String, bool)> {
    let size = width(&leaf.ty).min(4);
    let other = |values: Vec<(String, bool)>| -> Vec<(String, bool)> {
        let new = values.into_iter().filter(|(v, _)| *v != leaf.text);
        new.collect()
    };
    match leaf.kind {
        CellKind::Bool => vec![((leaf.text != "true").to_string(), true)],
        CellKind::Float => other(vec![("1.5".to_owned(), true), ("-2.25".to_owned(), true)]),
        CellKind::Integer => {
            let mut out = vec![(wide(size, 0x55), true), (wide(size, 0x2A), true)];
            out.extend(["85", "42", "7", "3", "2", "1", "0"].map(|v| (v.to_owned(), size == 1)));
            // A number the row is found by takes few values: the next ones are the likeliest, and come last.
            let next = leaf.text.parse::<u64>().ok();
            let next = next.into_iter().flat_map(|n| [n + 7, n + 1]);
            out.extend(next.map(|n| (n.to_string(), false)));
            other(out)
        }
        CellKind::Numbers => {
            let count = leaf.text.split_whitespace().count().max(1);
            let all = |v: String| vec![v; count].join(" ");
            other(vec![
                (all(wide(size, 0x55)), true),
                (all(wide(size, 0x2A)), true),
                (all("1".to_owned()), false),
                (all("0".to_owned()), false),
            ])
        }
        _ => match leaf.text.chars().count() {
            0 => vec![("Qz".to_owned(), true)],
            len => other(vec![("Q".repeat(len), true), ("Z".repeat(len), true)]),
        },
    }
}

/// How many bytes of the file a value of `leaf` may change.
fn room(leaf: &Leaf, value: &str, cell: Option<usize>) -> usize {
    let one = cell.unwrap_or_else(|| width(&leaf.ty));
    match leaf.kind {
        CellKind::Numbers => one * value.split_whitespace().count(),
        CellKind::Utf8 | CellKind::CodePage => value.len().max(leaf.text.len()) + 1,
        _ => one,
    }
}

/// The places two sets of bodies differ in, as file and byte.
type Places = BTreeSet<(usize, usize)>;

/// Where two sets of bodies differ; `None` when a body's length does.
fn differing(a: &[Vec<u8>], b: &[Vec<u8>]) -> Option<Places> {
    let same = a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.len() == y.len());
    same.then(|| {
        let files = a.iter().zip(b).enumerate();
        files
            .flat_map(|(file, (x, y))| {
                (0..x.len())
                    .filter(move |&i| x[i] != y[i])
                    .map(move |i| (file, i))
            })
            .collect()
    })
}

/// Why the bytes that changed with `value` (`at`) are not those of one value of `leaf`, when they are not. Each file is
/// looked at by itself: a number a record is found by stands once in its data file and once in its text file.
fn bytes_wrong(
    leaf: &Leaf,
    value: &str,
    cell: Option<usize>,
    at: Option<Places>,
) -> Option<String> {
    let text = matches!(leaf.kind, CellKind::Utf8 | CellKind::CodePage);
    let Some(at) = at else {
        let grows = text || (leaf.kind == CellKind::Numbers && !leaf.fixed);
        return (!grows).then(|| "the file's length changed".to_owned());
    };
    if at.is_empty() {
        return Some("no byte changed".to_owned());
    }
    let room = room(leaf, value, cell);
    let mut files: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (file, byte) in at {
        files.entry(file).or_default().push(byte);
    }
    files.values().find_map(|bytes| {
        let over = bytes[bytes.len() - 1] - bytes[0] + 1;
        // A list's numbers may lie between another list's (a skill's ability types and values).
        let apart = leaf.kind != CellKind::Numbers && over > room;
        (bytes.len() > room || apart).then(|| {
            let changed = bytes.len();
            format!("{changed} bytes changed over {over} for a value of {room}")
        })
    })
}

/// Every value of a table by its place.
type Held = BTreeMap<String, Leaf>;

/// The first value two tables differ in, by place; with `moved`, by name and value alone (a row found by what was
/// typed may stand elsewhere once saved).
fn first_other(a: &Held, b: &Held, moved: bool) -> Option<String> {
    let count = || format!("there are {} values, not {}", b.len(), a.len());
    if moved {
        let texts = |of: &Held| {
            let all = of.values().map(|l| (l.name.clone(), l.text.clone()));
            let mut all: Vec<_> = all.collect();
            all.sort();
            all
        };
        let (a, b) = (texts(a), texts(b));
        let other = a.iter().zip(&b).find(|(x, y)| x != y);
        return match other {
            Some((x, y)) => Some(format!("{} is {:?}, not {:?}", x.0, y.1, x.1)),
            None => (a.len() != b.len()).then(count),
        };
    }
    if a.len() != b.len() || a.keys().ne(b.keys()) {
        return Some(count());
    }
    let other = a.values().zip(b.values()).find(|(x, y)| x.text != y.text);
    other.map(|(x, y)| format!("{} is {:?}, not {:?}", x.name, y.text, x.text))
}

/// A field of a case, with what became of it.
#[derive(Debug, Clone)]
struct Field {
    name: String,
    ty: String,
    fate: Fate,
    /// The values that changed with it: the same bytes under another name, or what is only shown.
    follows: BTreeSet<String>,
}

impl Field {
    /// The row shows it a second time, from a row of one of its lists (a skill's first level): it is changed there.
    fn again(&self) -> bool {
        self.name.contains("].") && matches!(self.fate, Fate::ShownOnly(_))
    }
}

/// What one case gives: each field, and what was not as promised.
#[derive(Default)]
struct Run {
    fields: Vec<Field>,
    wrong: Vec<String>,
}

/// What a table opened from a case holds before anything is typed.
struct Opened<'a> {
    case: &'a Case,
    bodies: Vec<Vec<u8>>,
    before: Held,
}

impl Opened<'_> {
    /// An item's record typed into byte by byte: how many of its bytes the file takes that way. A byte that a value
    /// with a name holds is that value's: typed into as a byte it differs from the value, and the save is refused.
    fn record(&self, session: &Session, leaf: Leaf, wrong: &mut Vec<String>) -> Field {
        /// The values tried in each byte: 85 and 42.
        const TRIES: usize = 2;
        let (row, all) = (leaf.path.len() - 1, leaves(session, true, wrong));
        let bytes = all.into_iter().filter(|l| {
            l.name == leaf.name
                && l.path.len() == leaf.path.len()
                && l.path[..row] == leaf.path[..row]
        });
        let fields: Vec<Field> = bytes.map(|byte| self.typed(byte, TRIES, wrong)).collect();
        let stored = |f: &&Field| matches!(f.fate, Fate::Stored { .. });
        let kept = fields.iter().filter(stored).count();
        let refused = fields.iter().find(|f| !stored(f));
        let why = format!(
            "{kept} of its {} bytes were stored when typed into as bytes. Each of the others is held by a value with \
             a name and is typed into there, or has no place in this format: {}",
            fields.len(),
            refused.map_or("", |f| f.fate.why()),
        );
        Field {
            name: leaf.name,
            ty: leaf.ty,
            fate: match kept {
                0 => Fate::NoPlace(why),
                _ => Fate::Stored { limit: Some(why) },
            },
            follows: fields.iter().flat_map(|f| f.follows.clone()).collect(),
        }
    }

    /// Types the first `tries` values of `leaf` into a table opened afresh, saves it and reads it again.
    fn typed(&self, leaf: Leaf, tries: usize, wrong: &mut Vec<String>) -> Field {
        let field = |fate, follows| Field {
            name: leaf.name.clone(),
            ty: leaf.ty.clone(),
            fate,
            follows,
        };
        if let Some(why) = &leaf.shown_only {
            return field(Fate::ShownOnly(why.clone()), BTreeSet::new());
        }
        let (mut stored, mut whole, mut follows) = (false, false, BTreeSet::new());
        // Of the refusals, the first is of the largest value and the last of the likeliest one.
        let (mut refused, mut not_set) = (Vec::new(), Vec::new());
        for (value, fills) in values(&leaf).into_iter().take(tries) {
            // One value that the file took is enough: the next would be checked the same way.
            if stored {
                break;
            }
            let said = |what: String| format!("{}: {value}: {what}", leaf.name);
            let Ok(mut session) = self.case.open(&self.case.files) else {
                continue;
            };
            if let Err(e) = session.set(&leaf.path, &value) {
                not_set.push(e.to_string());
                continue;
            }
            let now = held(&session, wrong);
            if now.len() != self.before.len() {
                wrong.push(said("typing it changed which values there are".to_owned()));
                continue;
            }
            let changed = |(was, is): &(&Leaf, &Leaf)| was.text != is.text;
            let others: Vec<&Leaf> = (self.before.values().zip(now.values()))
                .filter(changed)
                .map(|(_, is)| is)
                .filter(|is| is.path != leaf.path)
                .collect();
            for other in &others {
                match moves(&leaf, other) {
                    true => drop(follows.insert(other.name.clone())),
                    false => wrong.push(said(format!("typing it also changed {}", other.name))),
                }
            }
            let files = match self.case.save(&session) {
                Ok(files) => files,
                Err(e) => {
                    refused.push(e.to_string());
                    continue;
                }
            };
            (stored, whole) = (true, whole | fills);
            match self.case.open(&files) {
                Err(e) => wrong.push(said(format!("saved, and the file does not open: {e}"))),
                Ok(again) => {
                    let after = held(&again, wrong);
                    if let Some(other) = first_other(&now, &after, leaf.identity) {
                        wrong.push(said(format!("saved and read again, {other}")));
                    }
                }
            }
            if !leaf.identity && others.is_empty() {
                let at = differing(&self.bodies, &self.case.bodies(&files));
                wrong.extend(bytes_wrong(&leaf, &value, self.case.cell, at).map(said));
            }
        }
        let first = |of: &[String]| of.first().cloned();
        let fate = match (stored, refused.pop(), not_set.pop()) {
            (true, ..) => Fate::Stored {
                limit: (!whole).then(|| first(&not_set).or(first(&refused)).unwrap_or_default()),
            },
            (false, Some(why), _) | (false, None, Some(why)) if leaf.identity => Fate::FoundBy(why),
            (false, Some(why), _) => Fate::NoPlace(why),
            (false, None, Some(why)) => Fate::ShownOnly(why),
            (false, None, None) => Fate::ShownOnly("it holds the only value there is".to_owned()),
        };
        field(fate, follows)
    }
}

fn run(case: &Case) -> Run {
    let mut out = Run::default();
    let session = match case.open(&case.files) {
        Ok(session) => session,
        Err(e) => {
            out.wrong.push(format!("not opened: {e}"));
            return out;
        }
    };
    match case.save(&session) {
        Ok(same) if same == case.files => {}
        Ok(_) => (out.wrong).push("saved as it opened, a file is not what it was".to_owned()),
        Err(e) => out.wrong.push(format!("not saved as it opened: {e}")),
    }
    let opened = Opened {
        case,
        bodies: case.bodies(&case.files),
        before: held(&session, &mut out.wrong),
    };
    for leaf in leaves(&session, false, &mut out.wrong) {
        let field = match leaf.name == ITEM_RECORD {
            true => opened.record(&session, leaf, &mut out.wrong),
            false => opened.typed(leaf, usize::MAX, &mut out.wrong),
        };
        out.fields.push(field);
    }
    out
}

/// Every case with what it gave, and the formats no file could be made for.
struct Runs {
    cases: Vec<(Case, Run)>,
    none: Vec<String>,
}

/// The runs of every case, made once for the tests of this module, the cases side by side.
static RUNS: LazyLock<Runs> = LazyLock::new(|| {
    let (mut cases, mut none) = cases::single_files();
    let (more, fewer) = cases::episode_8();
    cases.extend(more);
    none.extend(fewer);
    let runs: Vec<Run> = std::thread::scope(|scope| {
        let running: Vec<_> = (cases.iter().map(|case| scope.spawn(|| run(case)))).collect();
        (running.into_iter().map(|r| r.join().unwrap())).collect()
    });
    Runs {
        cases: cases.into_iter().zip(runs).collect(),
        none,
    }
});

#[test]
fn a_value_typed_into_any_table_changes_itself_alone_and_reads_back_from_the_file() {
    let wrong: Vec<String> = (RUNS.cases.iter())
        .flat_map(|(case, run)| {
            let said = move |w: &String| format!("{}, {}: {w}", case.family, case.format);
            run.wrong.iter().map(said)
        })
        .collect();
    let first: Vec<&str> = wrong.iter().map(String::as_str).take(20).collect();
    assert!(
        wrong.is_empty(),
        "{} in all:\n{}",
        wrong.len(),
        first.join("\n")
    );
}

#[test]
fn every_kind_of_table_is_there_in_each_of_its_formats_and_keeps_what_is_typed() {
    let families: BTreeSet<&str> = RUNS.cases.iter().map(|(case, _)| case.family).collect();
    for kind in Kind::ALL {
        assert!(families.contains(kind.file_name()), "{}", kind.file_name());
    }
    // The five tables of numbers only Episode 8 has stand beside the twelve kinds.
    assert_eq!(families.len(), Kind::ALL.len() + 5, "{families:?}");
    for (case, run) in &RUNS.cases {
        let own = || run.fields.iter().filter(|f| !f.again());
        let stored = |f: &&Field| matches!(f.fate, Fate::Stored { .. });
        let (stored, all) = (own().filter(stored).count(), own().count());
        // More than half of what a table shows can be typed into and is kept, in the poorest format too.
        assert!(
            stored * 2 > all,
            "{}, {}: {stored} of {all}",
            case.family,
            case.format
        );
    }
    // A format is left out only where its client has no such file.
    assert_eq!(RUNS.none.len(), 5, "{:?}", RUNS.none);
    assert!(RUNS.none.iter().all(|n| n.contains("client has no")));
}

/// The lengths a file is cut to and the bytes it is damaged at: every one of a small file, a spread of a large one
/// with its first and last bytes whole.
fn places(len: usize) -> Vec<usize> {
    const ALL: usize = 2048;
    const SPREAD: usize = 400;
    if len <= ALL {
        return (0..len).collect();
    }
    let ends = (0..256).chain(len - 256..len);
    let spread = (0..SPREAD).map(|i| 256 + i * (len - 512) / SPREAD);
    let all: BTreeSet<usize> = ends.chain(spread).collect();
    all.into_iter().collect()
}

/// A file cut short anywhere, or with any one byte turned over, is refused in words or read: reading it never stops
/// the studio, whatever the bytes say of counts and lengths. Each file is tried as it lies in its client and without
/// its envelope, where the reader meets the damage itself.
#[test]
fn a_cut_or_damaged_file_is_refused_or_read_and_never_stops_the_reader() {
    let stopped = |case: &Case| -> Vec<String> {
        let mut out = Vec::new();
        let mut tried = |files: &[Vec<u8>], what: String| {
            let read = std::panic::AssertUnwindSafe(|| drop(case.open(files)));
            if std::panic::catch_unwind(read).is_err() {
                out.push(format!("{}, {}: {what}", case.family, case.format));
            }
        };
        for bodies in [case.files.clone(), case.bodies(&case.files)] {
            for file in 0..bodies.len() {
                for at in places(bodies[file].len()) {
                    let mut cut = bodies.clone();
                    cut[file].truncate(at);
                    tried(&cut, format!("file {} cut to {at} bytes", file + 1));
                    let mut turned = bodies.clone();
                    turned[file][at] ^= 0xFF;
                    tried(&turned, format!("file {}, byte {at} turned over", file + 1));
                }
            }
        }
        out
    };
    let all: Vec<String> = std::thread::scope(|scope| {
        let cases = RUNS.cases.iter().map(|(case, _)| case);
        let running: Vec<_> = cases.map(|case| scope.spawn(|| stopped(case))).collect();
        (running.into_iter().flat_map(|r| r.join().unwrap())).collect()
    });
    let first: Vec<&str> = all.iter().map(String::as_str).take(30).collect();
    assert!(
        all.is_empty(),
        "{} in all:\n{}",
        all.len(),
        first.join("\n")
    );
}
