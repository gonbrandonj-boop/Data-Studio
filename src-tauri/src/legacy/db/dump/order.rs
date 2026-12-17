//! The order rows are changed in, so that a unique index never sees one value twice.

use std::collections::HashMap;

use super::catalog::Table;
use super::changes::{Changed, value};
use super::read::{self, Row};
use crate::error::{CommandError, CommandResult};

/// `changed` in an order a unique index allows at every step: a row takes a value only after the row that had it gave it
/// up. Letters count as the same in any case, as SQL Server mostly has it. Refused when rows trade values in a ring.
pub(super) fn in_order(
    table: &Table,
    key: &[usize],
    changed: Vec<Changed>,
    removed: &[Row],
    held: &[Row],
) -> CommandResult<Vec<Changed>> {
    let places = |names: &[String]| -> Vec<usize> {
        (names.iter())
            .filter_map(|n| table.columns.iter().position(|c| &c.name == n))
            .collect()
    };
    let mut unique: Vec<Vec<usize>> = (table.indexes.iter())
        .filter(|i| i.unique)
        .map(|i| places(&i.columns))
        .collect();
    unique.push(places(&table.key));
    unique.retain(|u| {
        u != key
            && changed
                .iter()
                .any(|c| c.columns.iter().any(|x| u.contains(x)))
    });
    if unique.is_empty() {
        return Ok(changed);
    }
    let of = |columns: &[usize], row: &Row| -> Option<Vec<String>> {
        let lower = |&c: &usize| value(table, c, row).map(|t| t.to_lowercase());
        columns.iter().map(lower).collect()
    };
    let mut taken: Vec<HashMap<Vec<String>, usize>> = Vec::new();
    for columns in &unique {
        let mut count = HashMap::new();
        for name in held.iter().filter_map(|row| of(columns, row)) {
            *count.entry(name).or_insert(0) += 1;
        }
        for name in removed.iter().filter_map(|row| of(columns, row)) {
            *count.entry(name).or_insert(1) -= 1;
        }
        taken.push(count);
    }
    let mut out = Vec::with_capacity(changed.len());
    let mut waiting = changed;
    while !waiting.is_empty() {
        let before = waiting.len();
        let mut still = Vec::new();
        for change in waiting {
            let moves: Vec<_> = (unique.iter().zip(&taken).enumerate())
                .filter_map(|(at, (columns, taken))| {
                    let (old, new) = (of(columns, &change.old), of(columns, &change.new));
                    let free = (new.as_ref()).is_none_or(|n| taken.get(n).is_none_or(|&t| t == 0));
                    (old != new).then_some((at, old, new, free))
                })
                .collect();
            if moves.iter().any(|(.., free)| !free) {
                still.push(change);
                continue;
            }
            for (at, old, new, _) in moves {
                if let Some(count) = old.and_then(|old| taken[at].get_mut(&old)) {
                    *count = count.saturating_sub(1);
                }
                if let Some(new) = new {
                    *taken[at].entry(new).or_insert(0) += 1;
                }
            }
            out.push(change);
        }
        waiting = still;
        if waiting.len() == before {
            let row = read::row_name(table, None, &waiting[0].old);
            return Err(CommandError::new(
                "invalid_input",
                format!(
                    "{}: rows trade values that must be unique, among them {row}, which no order of changes \
                     allows. Give one of them a value no row has, save the changes, then the other way round.",
                    table.name
                ),
            ));
        }
    }
    Ok(out)
}
