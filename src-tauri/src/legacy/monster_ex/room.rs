//! The server's numbers a monsterEx.SData has no room for: `Money1` may be an `int` in the database and is two bytes in
//! the file. [`super::make`] lists them, [`super::take`] refuses them, and [`lowered`] warns of a script that would put
//! the file's smaller ones over them.

use std::fmt;

use serde::{Deserialize, Serialize};
use studio_formats::sdata::monster_ex::script::{self, Form, Negatives};
use studio_formats::sdata::monster_ex::{self as ex, ExRecord};

use super::other::{With, other};
use crate::commands::tables::with_doc;
use crate::error::CommandResult;
use crate::state::AppState;

/// A number of the server outside its column's range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Unfit {
    pub id: u32,
    pub name: String,
    pub column: String,
    /// As text: the window sends it back, and a `bigint` is no number there.
    pub server: String,
    /// The nearest number the file can hold.
    pub file: i64,
}

impl Unfit {
    /// `None` for a value the column `column` holds as it is, and for no column of a number.
    pub fn of(id: u32, name: &str, column: &str, value: i64) -> Option<Self> {
        let range = ex::range(column)?;
        (!range.contains(&value)).then(|| Self {
            id,
            name: name.to_owned(),
            column: column.to_owned(),
            server: value.to_string(),
            file: value.clamp(*range.start(), *range.end()),
        })
    }

    /// Below the column's smallest number, not above its largest.
    pub fn below(&self) -> bool {
        self.server.starts_with('-')
    }
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let who = super::named(self.id, Some(&self.name));
        let (column, server, file) = (&self.column, &self.server, self.file);
        let most = if self.below() { "down" } else { "up" };
        write!(
            f,
            "monster {who}, {column}: {server} (this file holds {most} to {file})"
        )
    }
}

/// The first of `unfit` in words, and how many more there are.
pub(super) fn first_of(unfit: &[Unfit]) -> String {
    let lines: Vec<String> = unfit.iter().map(Unfit::to_string).collect();
    script::first_of(&lines)
}

/// What a script of both whole tables would make smaller in the database, because the file has no room for it: from
/// `database`, or without one the values that stand at their column's largest number. Nothing for a script of changes.
pub(crate) fn lowered(
    state: &AppState,
    id: u64,
    form: Form,
    database: Option<With>,
) -> CommandResult<Vec<String>> {
    // Episode 8's own file holds every number whole.
    if with_doc(state, id, |doc| Ok(doc.session.doc.schema_id))? != super::EX {
        return Ok(Vec::new());
    }
    // shStudio's own form puts no number below 0 back.
    let held = match form {
        Form::Changes => return Ok(Vec::new()),
        Form::Everything => (super::firsts(state).get(&id)).map(|f| f.held.clone()),
        Form::ShStudio => None,
    }
    .unwrap_or_default();
    let (here, _) = super::file_of(state, id, None)?;
    let names = super::names(state, id)?;
    let monsters = || here.monsters.iter().zip(names.iter().map(String::as_str));
    let mut notes = Vec::new();
    match database.map(|with| other(state, with, &here)) {
        Some(Ok(db)) => {
            let unfit: Vec<Unfit> = monsters()
                .filter_map(|(m, name)| Some((m, name, db.monsters.get(&m.id)?)))
                .flat_map(|(m, name, there)| {
                    let values = (db.columns.iter())
                        .filter_map(|(c, _)| Some((c, there.values.get(c).copied()??)));
                    values
                        .filter(|(c, v)| script::written(form, m, c, &held) != *v)
                        .filter_map(|(c, v)| Unfit::of(m.id, name, c, v))
                        .collect::<Vec<_>>()
                })
                .collect();
            if !unfit.is_empty() {
                notes.push(format!(
                    "{} has numbers this file has no room for: {}. This script would put the file's numbers over them. \"Only what changed\" leaves them alone",
                    db.label,
                    first_of(&unfit)
                ));
            }
            return Ok(notes);
        }
        Some(Err(e)) => notes.push(format!(
            "The database could not be compared with this table: {}",
            e.message
        )),
        None => {}
    }
    let most: Vec<String> = monsters()
        .flat_map(|(m, name)| at_most(m, name, &held))
        .collect();
    if !most.is_empty() {
        notes.push(format!(
            "The server may have more than this file has room for, where a value stands at the largest number the file can hold: {}. This script would then put the smaller number there. Connect the database to be told, or use \"Only what changed\"",
            script::first_of(&most)
        ));
    }
    Ok(notes)
}

/// The values of `m` that stand at their column's largest number, those of `held` left out.
fn at_most(m: &ExRecord, name: &str, held: &Negatives) -> Vec<String> {
    let who = super::named(m.id, Some(name));
    ex::server_columns()
        .filter_map(|column| {
            let value = script::sent(m, &column, held);
            (value == *ex::range(&column)?.end())
                .then(|| format!("monster {who}, {column}: {value}"))
        })
        .collect()
}
