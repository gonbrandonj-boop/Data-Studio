//! `docs/FIELD_COVERAGE.md`: what each format keeps of each field, written from the runs of this module.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use super::{ITEM_RECORD, RUNS, Run, Runs, cases::Case};

const INTRO: &str = "# What each format keeps of each field

Written by a test (`crates/studio-tables/src/sdata/tests/coverage.rs`); do not edit by hand. For every kind of
table, in every format the studio reads and writes it in, each field the grid shows was typed into by itself, the
table was saved the way the window saves it, and the file was read again. The tables are made up for the test: this
says what the studio's own reader and writer do. It does not say what the game does with a value.

What a cell of the tables below says:

- **stored**: the file took the value and gave it back.
- **stored, within a limit**: it took a smaller value; the note says why the largest was refused.
- **found by it**: the row is found by this value. It was refused here because the value tried was taken or would
  leave a gap; the note has the refusal. Rows get their numbers when they are made, or by Renumber.
- **no place**: the format has nowhere to keep it. The save is refused with nothing written, and says so.
- **shown only**: the table shows it and does not let it be typed into; the note says where it comes from.
- **-**: the table of that format has no such field.

For every value that was stored the test also holds that: typing it changed no other value of the table, but one
that is the same bytes under another name or one that is only shown (listed under each table); the file read again
held exactly what the table held; in each file no more bytes changed than the value has, in one run; and a table
saved with nothing changed is its file byte for byte. So a byte the studio has no name for stays as it was.

Two more tests stand beside this file. One cuts every one of these files short at each length and turns each byte
over: the reader refuses in words or reads, and never stops. The other does the typing on real clients' own tables,
when a folder of clients is given to it (it is not run without one): the file changes in no more bytes than the
value has, and reads again as typed.
";

fn file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/FIELD_COVERAGE.md")
}

fn counts(run: &Run) -> [usize; 6] {
    let own = || run.fields.iter().filter(|f| !f.again());
    let of = |word: &str| own().filter(|f| f.fate.word() == word).count();
    let words = [
        "stored",
        "stored, within a limit",
        "found by it",
        "no place",
        "shown only",
    ];
    let [a, b, c, d, e] = words.map(of);
    [own().count(), a, b, c, d, e]
}

/// The table of one kind: a column a format, a row a field, and the notes its cells point at.
fn family(out: &mut String, name: &str, of: &[&(Case, Run)]) {
    let letter = |i: usize| char::from(b'A' + i as u8);
    let _ = writeln!(out, "\n## {name}\n");
    for (i, (case, _)) in of.iter().enumerate() {
        let files = case.names.join(" and ");
        let _ = writeln!(
            out,
            "- **{}**: {}, read from `{files}`",
            letter(i),
            case.format
        );
    }
    let mut fields: Vec<(&str, &str)> = Vec::new();
    for field in of.iter().flat_map(|(_, run)| &run.fields) {
        if !field.again() && !fields.iter().any(|(n, _)| *n == field.name) {
            fields.push((&field.name, &field.ty));
        }
    }
    let head: Vec<String> = (0..of.len()).map(|i| letter(i).to_string()).collect();
    let _ = writeln!(out, "\n| Field | Type | {} |", head.join(" | "));
    let _ = writeln!(out, "|---|---|{}", "---|".repeat(of.len()));
    let mut notes: Vec<String> = Vec::new();
    let mut moves: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, ty) in fields {
        let cells: Vec<String> = (of.iter())
            .map(|(_, run)| {
                let Some(field) = run.fields.iter().find(|f| f.name == name) else {
                    return "-".to_owned();
                };
                let with = moves.entry(name).or_default();
                for other in &field.follows {
                    if other != ITEM_RECORD && !with.contains(&other.as_str()) {
                        with.push(other);
                    }
                }
                let why = field.fate.why().replace('|', "/");
                if why.is_empty() {
                    return field.fate.word().to_owned();
                }
                let at = notes.iter().position(|n| *n == why).unwrap_or_else(|| {
                    notes.push(why);
                    notes.len() - 1
                });
                format!("{} [{}]", field.fate.word(), at + 1)
            })
            .collect();
        let _ = writeln!(out, "| `{name}` | {ty} | {} |", cells.join(" | "));
    }
    if !notes.is_empty() {
        out.push('\n');
    }
    for (i, note) in notes.iter().enumerate() {
        let _ = writeln!(out, "{}. {note}", i + 1);
    }
    let moves: Vec<_> = moves
        .into_iter()
        .filter(|(_, with)| !with.is_empty())
        .collect();
    if !moves.is_empty() {
        let _ = writeln!(out, "\nTyped into, these change another value with them:\n");
    }
    for (name, with) in moves {
        let with: Vec<String> = with.iter().map(|w| format!("`{w}`")).collect();
        let _ = writeln!(out, "- `{name}`: {}", with.join(", "));
    }
    let all = || of.iter().flat_map(|(_, run)| &run.fields);
    if all().any(|f| f.follows.contains(ITEM_RECORD)) {
        let _ = writeln!(
            out,
            "\nEvery value of an item's record also stands in `{ITEM_RECORD}`, the record as its bytes: a value typed \
             into changes its bytes there, and nothing else of them."
        );
    }
    let again = all().filter(|f| f.again());
    let mut again: Vec<&str> = again.map(|f| f.name.as_str()).collect();
    again.sort_unstable();
    again.dedup();
    if !again.is_empty() {
        let _ = writeln!(
            out,
            "\nThe row also shows {} values of a row of one of its lists (`{}` and the like): they are changed in \
             that row, and are not listed again.",
            again.len(),
            again[0]
        );
    }
}

pub(super) fn render(runs: &Runs) -> String {
    let mut out = String::from(INTRO);
    out.push_str(
        "\n## In numbers\n\n| Table | Format | Fields | Stored | Within a limit | Found by it | No place | Shown only |\n\
         |---|---|---|---|---|---|---|---|\n",
    );
    for (case, run) in &runs.cases {
        let n = counts(run).map(|n| n.to_string()).join(" | ");
        let _ = writeln!(out, "| {} | {} | {n} |", case.family, case.format);
    }
    out.push_str("\nNo file was made where a client has no such table:\n\n");
    for none in &runs.none {
        let _ = writeln!(out, "- {none}");
    }
    let mut families: Vec<&str> = Vec::new();
    for (case, _) in &runs.cases {
        if !families.contains(&case.family) {
            families.push(case.family);
        }
    }
    for name in families {
        let of: Vec<&(Case, Run)> = (runs.cases.iter())
            .filter(|(case, _)| case.family == name)
            .collect();
        family(&mut out, name, &of);
    }
    out
}

/// The file in `docs` is the text above. With `STUDIO_FILL_DOCS` set, a file that differs is written again and the
/// test still fails, so a run that wrote is never taken for one that passed.
#[test]
fn the_field_coverage_document_is_what_the_tables_give() {
    let wanted = render(&RUNS);
    let have = std::fs::read_to_string(file()).unwrap_or_default();
    if have.replace("\r\n", "\n") == wanted {
        return;
    }
    if std::env::var_os("STUDIO_FILL_DOCS").is_some() {
        std::fs::write(file(), &wanted).unwrap();
        panic!("docs/FIELD_COVERAGE.md was written again from the tables: run the test once more");
    }
    panic!(
        "docs/FIELD_COVERAGE.md is not what the tables give: run this test with STUDIO_FILL_DOCS=1 to write it"
    );
}
