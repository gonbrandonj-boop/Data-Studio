//! What the table and the server disagree on, shown before a save: warnings, which block nothing. The server's
//! columns are the old `PS_GameDefs`'s: `MobName varchar(40)`, `MobID` and every two-byte value but `QuestItemID` a
//! signed `smallint`, `DropRate` an `int` (`PS_GameDefs`).

use super::{COLUMNS, LIST, from_doc, place_name};
use crate::error::Result;
use crate::sdata::fields::{bytes_of, tables_of};
use crate::tables::text::CodePage;
use crate::tables::{Issue, Step, TableDocument};

/// The letters of the server's `MobName`.
pub(super) const NAME: usize = 40;
/// The most a `smallint` holds.
const SMALL: i64 = i16::MAX as i64;

/// The bytes of `name` in its code page: a letter of East Asia takes two.
fn length(name: &str) -> usize {
    name.chars()
        .map(|c| if c >= '\u{3000}' { 2 } else { 1 })
        .sum()
}

/// The values of `m` the server's columns have no room for: the column, the value and the most it holds. Not the signed
/// two-byte ones (`money1`): a server may have them as `int`, with numbers above 32767.
pub(super) fn too_large(m: &super::ExRecord) -> Vec<(String, i64, i64)> {
    let small = COLUMNS
        .iter()
        .filter(|(name, _, width, signed)| *width == 2 && !signed && *name != "questitemid")
        .map(|(name, ..)| ((*name).to_owned(), m.value(name).unwrap_or_default(), SMALL));
    let places = m.drops().into_iter().enumerate().flat_map(|(p, (g, r))| {
        [
            (place_name("grade", p), i64::from(g), SMALL),
            (place_name("rate", p), i64::from(r), i64::from(i32::MAX)),
        ]
    });
    std::iter::once(("mobid".to_owned(), i64::from(m.id), SMALL))
        .chain(small)
        .chain(places)
        .filter(|(_, value, most)| value > most)
        .collect()
}

/// What is odd in one row: the column, and why.
fn of_row(m: &super::ExRecord, name: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |column: &str, why: String| out.push((column.to_owned(), why));
    for (column, value, most) in too_large(m) {
        add(
            &column,
            format!("{column} is {value}; the server's goes up to {most}"),
        );
    }
    if length(name) > NAME {
        add(
            "mobname",
            format!(
                "its name takes {} bytes, the server's MobName {NAME}",
                length(name)
            ),
        );
    }
    if name.chars().any(char::is_control) {
        add(
            "mobname",
            "its name has a line break or another control character: no script is written with it"
                .into(),
        );
    }
    for (p, (grade, rate)) in m.drops().into_iter().enumerate() {
        let n = p + 1;
        match (grade, rate) {
            (1.., 0) => add(
                &place_name("rate", p),
                format!("drop place {n} has grade {grade} and no rate: it never drops"),
            ),
            (0, 1..) => add(
                &place_name("grade", p),
                format!("drop place {n} has a rate and no grade: it drops nothing"),
            ),
            _ => {}
        }
    }
    out
}

/// The warnings of a monsterEx table, each on its cell.
pub(crate) fn check(doc: &TableDocument, _entry: Option<&str>) -> Vec<Issue> {
    rows(doc).unwrap_or_else(|e| {
        vec![Issue {
            severity: "error",
            message: e.to_string(),
            path: Vec::new(),
        }]
    })
}

fn rows(doc: &TableDocument) -> Result<Vec<Issue>> {
    let (schema, root) = (&doc.schema, &doc.root);
    let file = from_doc(schema, root, None, CodePage::default(), &mut Vec::new())?;
    let mut out = Vec::new();
    let records = file.monsters.iter().zip(tables_of(schema, root, LIST)?);
    for (i, (m, row)) in records.enumerate() {
        let name = String::from_utf8_lossy(&bytes_of(schema, row, "mobname")?).into_owned();
        for (column, why) in of_row(m, &name) {
            out.push(Issue {
                severity: "warning",
                message: format!("{} {name}: {why}", m.id),
                path: vec![
                    Step::Field(LIST.to_owned()),
                    Step::Index(i),
                    Step::Field(column),
                ],
            });
        }
    }
    Ok(out)
}
