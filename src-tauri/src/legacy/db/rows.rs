//! Rows a review adds to the database: a row the client's table holds and the database lacks, as one `INSERT` in the
//! save's own transaction, read back like every other write and taken back by the save's undo script. Each column the
//! client's file has a value for takes it. Every other column takes the value of the row named as its model (offered:
//! the row the new one was copied from), or is left to the database when no model is named.
//!
//! Rows are never removed here: players may hold what they name (`server_link.rs` `compare`).

use serde::{Deserialize, Serialize};
use studio_formats::server_tables::{ITEMS, SKILLS};

use super::browse::{self, DbColumn};
use super::edit::MobEdits;
use super::script::{self, Statement, Target, Value};
use super::sync::{Planned, Sides, key_of, refuse};
use crate::error::CommandResult;

/// A row to add: the key of the client's row, and the key of the database's row whose values fill the columns the
/// client's file has none for (`None`: those columns are left to the database).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RowAdd {
    pub key: String,
    pub like: Option<String>,
}

/// A row of the client's table the database lacks, as a review offers to add it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Addable {
    /// The client table's row.
    pub row: usize,
    pub key: String,
    /// The database's row the new one was copied from in the client's table, when the database has one such row.
    pub like: Option<String>,
}

/// What a review sends besides the values picked: monsters' values the client's file has no place for, and rows the
/// database lacks. All of it is one transaction.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct More<'a> {
    pub mobs: &'a [MobEdits],
    pub adds: &'a [RowAdd],
}

impl<'a> More<'a> {
    #[cfg(test)]
    pub(crate) fn mobs(mobs: &'a [MobEdits]) -> Self {
        Self { mobs, adds: &[] }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.mobs.is_empty() && self.adds.is_empty()
    }

    /// The values and rows it sends.
    pub(crate) fn len(&self) -> usize {
        self.mobs.iter().map(|e| e.edits.len()).sum::<usize>() + self.adds.len()
    }
}

/// The database's row offered as the model of the client's row `key`: the one it was copied from.
fn model_of(sides: &Sides, key: &str) -> Option<String> {
    let source = sides.client.source_of(key)?;
    // A skill is copied whole: each of its levels is modelled on the same level of the skill it comes from.
    let like = match (sides.pair.paired.table == &SKILLS, key.split_once('/')) {
        (true, Some((_, level))) => format!("{source}/{level}"),
        _ => source.to_owned(),
    };
    (sides.counts.get(&like) == Some(&1)).then_some(like)
}

/// The rows among `rows` of the client's table that the database lacks, each with the model offered for it.
pub(super) fn addable(sides: &Sides, rows: &std::collections::HashSet<usize>) -> Vec<Addable> {
    use studio_formats::server_link::What;
    (sides.differences.iter())
        .filter(|d| matches!(d.what, What::Add))
        .filter_map(|d| Some((d.row.filter(|r| rows.contains(r))?, d)))
        .map(|(row, d)| Addable {
            row,
            key: d.key.clone(),
            like: model_of(sides, &d.key),
        })
        .collect()
}

/// The database's columns of `sides` the client's file has no value for, and that the database does not number itself:
/// what a model fills.
pub(super) fn unpaired(sides: &Sides) -> Vec<String> {
    let pair = &sides.pair;
    (pair.columns.iter())
        .filter(|c| !c.identity && !is_key(sides, c) && paired_at(sides, c).is_none())
        .filter(|c| of_key(sides, c, "0").is_none())
        .map(|c| c.name.clone())
        .collect()
}

fn is_key(sides: &Sides, column: &DbColumn) -> bool {
    let keys = sides.pair.paired.table.keys;
    keys.iter().any(|k| k.eq_ignore_ascii_case(&column.name))
}

/// The value of `column` that the key itself says, in the row `key`: an item's `Type` and `TypeID`, which its `ItemID`
/// is made of (`server_link.rs` `values`: type × 1000 + id). Never taken from a model.
fn of_key(sides: &Sides, column: &DbColumn, key: &str) -> Option<String> {
    if sides.pair.paired.table != &ITEMS {
        return None;
    }
    let id = key.trim().parse::<u64>().ok();
    match column.name.to_ascii_lowercase().as_str() {
        "type" => Some(id.map_or_else(String::new, |id| (id / 1000).to_string())),
        "typeid" => Some(id.map_or_else(String::new, |id| (id % 1000).to_string())),
        _ => None,
    }
}

/// The place among the pairing's columns of the client's value of `column`.
fn paired_at(sides: &Sides, column: &DbColumn) -> Option<usize> {
    let paired = &sides.pair.paired.columns;
    paired
        .iter()
        .position(|p| p.server.eq_ignore_ascii_case(&column.name))
}

/// The client's value `typed` of the pairing's column `at`, as the new row takes it. A number the client's file keeps
/// one byte of is the model's whole number, when the model's low byte is that byte: the copy says the same.
fn whole(sides: &Sides, at: usize, typed: &str, model: Option<&str>) -> String {
    let paired = &sides.pair.paired;
    let same_byte = |m: &&str| {
        m.trim()
            .parse::<u32>()
            .is_ok_and(|n| (n & 0xFF).to_string() == typed.trim())
    };
    match model
        .filter(|_| paired.low(&paired.columns[at]))
        .filter(same_byte)
    {
        Some(model) => model.to_owned(),
        None => typed.to_owned(),
    }
}

/// The model row `like` of `add`, as read; refused unless the database has exactly one.
fn model<'a>(sides: &'a Sides, like: &str) -> CommandResult<&'a [Option<String>]> {
    let table = &sides.pair.table;
    match (
        sides.counts.get(like).copied().unwrap_or_default(),
        sides.rows.get(like),
    ) {
        (1, Some(row)) => Ok(row),
        (0, _) | (_, None) => Err(refuse(format!(
            "{table} has no row {like} to take the other values from. Nothing was sent"
        ))),
        (n, _) => Err(refuse(format!(
            "{n} rows of {table} have the key {like}: none is taken as the model. Nothing was sent"
        ))),
    }
}

/// The statements that add `adds` to the database, in `target`'s dialect and names, added to `into`: one `INSERT`
/// per row, its read back, and the `DELETE` that takes it back. Refused, before anything is sent, for a row the
/// client no longer has or the database already has, a model that is not one row, or a value its column cannot hold.
pub(super) fn append(
    sides: &Sides,
    adds: &[RowAdd],
    target: &Target,
    into: &mut Planned,
) -> CommandResult<()> {
    let pair = &sides.pair;
    let name = target.table(&pair.table);
    for (i, add) in adds.iter().enumerate() {
        let key = &add.key;
        if adds[..i].iter().any(|a| &a.key == key) {
            return Err(refuse(format!(
                "Row {key} is added twice. Nothing was sent"
            )));
        }
        let Some((_, client)) = sides.client.get(key) else {
            return Err(refuse(format!(
                "{key}: the client's table has no such row any more. Look at it again. Nothing was sent"
            )));
        };
        if sides.counts.get(key).copied().unwrap_or_default() > 0 {
            return Err(refuse(format!(
                "{} has a row {key} already. Look at it again. Nothing was sent",
                pair.table
            )));
        }
        let model = add.like.as_deref().map(|l| model(sides, l)).transpose()?;
        let found: Vec<(&DbColumn, Value)> = (key_of(pair, key)?.into_iter())
            .map(|(c, text)| Ok((c, script::value_of(c, Some(text))?)))
            .collect::<CommandResult<_>>()?;
        let mut values: Vec<(&DbColumn, Value)> = Vec::new();
        let mut wanted: Vec<(DbColumn, String)> = Vec::new();
        for (at, column) in pair.columns.iter().enumerate() {
            if column.identity || is_key(sides, column) {
                continue;
            }
            let held = model.map(|row| row.get(at).cloned().flatten());
            let text = match (paired_at(sides, column), held) {
                _ if of_key(sides, column, key).is_some() => of_key(sides, column, key),
                (Some(p), held) => {
                    let typed = client.get(p).copied().unwrap_or_default();
                    Some(whole(sides, p, typed, held.flatten().as_deref()))
                }
                // Bytes are read as hex, which is not what the column takes: left to the database.
                (None, Some(held)) if !column.is_binary() => held,
                (None, _) => continue,
            };
            values.push((column, script::value_of(column, text.as_deref())?));
            wanted.extend(text.map(|t| (column.clone(), t)));
        }
        let all: Vec<&(&DbColumn, Value)> = found.iter().chain(&values).collect();
        let names: Vec<String> = all.iter().map(|(c, _)| target.name(&c.name)).collect();
        let marks: Vec<String> = (1..=all.len())
            .map(|n| browse::param(target.engine, n))
            .collect();
        into.undo
            .push(super::undo::insert(target, &name, &found, &values));
        into.writes.push(Statement {
            text: format!(
                "INSERT INTO {name} ({}) VALUES ({})",
                names.join(", "),
                marks.join(", ")
            ),
            params: all.iter().map(|(_, v)| v.clone()).collect(),
        });
        // A row with no value but its key is read back by the key itself.
        if wanted.is_empty() {
            let keys = key_of(pair, key)?;
            wanted.extend(keys.into_iter().map(|(c, t)| (c.clone(), t.to_owned())));
        }
        into.checks
            .push(super::edit::check(target, &pair.table, &found, wanted));
        let like = add.like.as_deref().unwrap_or_default();
        into.from.push_str(&format!("add|{key}|{like}\n"));
    }
    Ok(())
}
