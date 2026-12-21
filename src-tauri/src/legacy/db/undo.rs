//! What takes a save to a database back: for each statement the save sends, the statement that puts its row as it
//! was. It changes a row only while the row still holds what the save wrote, so a row changed since is left alone (the
//! statement then reports 0 rows). The studio never sends these: they are kept as a script beside the save's own
//! ([`super::save`]), for a person to read and run.

use super::browse::{self, DbColumn};
use super::script::{self, Statement, Target, Value, text_of, text_param};

/// The end of the name of a save's take-back script, before `.sql`.
pub(super) const END: &str = "-undo";

/// What takes one write back: the statement, or why there is none.
pub(super) type Back = Result<Statement, String>;

/// `column` still holding `value`, as a save wrote it: a number by its value, a text by its letters, as the save's own
/// statement matches what it replaces.
fn holds(target: &Target, column: &DbColumn, value: &Value, params: &mut Vec<Value>) -> String {
    if *value == Value::Null {
        return format!("{} IS NULL", target.name(&column.name));
    }
    params.push(value.clone());
    let n = params.len();
    match value {
        Value::Text(_) if !script::is_number(column) => format!(
            "{} = {}",
            text_of(target, column),
            text_param(target.engine, n)
        ),
        _ => format!(
            "{} = {}",
            target.name(&column.name),
            browse::param(target.engine, n)
        ),
    }
}

/// The row `key` finds, as the save's own statements find it, then each of `written` still held.
fn found(
    target: &Target,
    key: &[(&DbColumn, Value)],
    written: &[(&DbColumn, Value)],
    params: &mut Vec<Value>,
) -> Vec<String> {
    let mut by = Vec::new();
    for (column, value) in key {
        params.push(value.clone());
        let mark = browse::param(target.engine, params.len());
        by.push(format!("{} = {mark}", target.name(&column.name)));
    }
    by.extend(written.iter().map(|(c, v)| holds(target, c, v, params)));
    by
}

/// Takes back an `UPDATE` of `table` (named as the statement names it) that wrote `news` over `olds` in the row `key`
/// finds: the old values again, where the row still holds the new. `olds` is in `news`' order; `None` is a NULL.
pub(super) fn update(
    target: &Target,
    table: &str,
    key: &[(&DbColumn, Value)],
    news: &[(&DbColumn, Value)],
    olds: &[(&DbColumn, Option<String>)],
) -> Back {
    let mut params = Vec::new();
    let mut set = Vec::new();
    for (column, old) in olds {
        // Bytes are read as hex, which is not what the column takes.
        if column.is_binary() {
            return Err(format!("{} holds bytes", column.name));
        }
        let value = script::value_of(column, old.as_deref()).map_err(|e| e.message)?;
        params.push(value);
        let mark = browse::param(target.engine, params.len());
        set.push(format!("{} = {mark}", target.name(&column.name)));
    }
    if set.is_empty() {
        return Err("it changed no value".to_owned());
    }
    let by = found(target, key, news, &mut params);
    Ok(Statement {
        text: format!(
            "UPDATE {table} SET {} WHERE {}",
            set.join(", "),
            by.join(" AND ")
        ),
        params,
    })
}

/// Takes back an `INSERT` into `table` of the row `key` and `values`: that row removed, while it holds those values.
pub(super) fn insert(
    target: &Target,
    table: &str,
    key: &[(&DbColumn, Value)],
    values: &[(&DbColumn, Value)],
) -> Back {
    let mut params = Vec::new();
    let by = found(target, key, values, &mut params);
    if by.is_empty() {
        return Err("nothing finds its row".to_owned());
    }
    Ok(Statement {
        text: format!("DELETE FROM {table} WHERE {}", by.join(" AND ")),
        params,
    })
}

/// The take-back script of a save whose statements `backs` take back (in the save's order), under `header`: the last
/// statement taken back first, and each one without a take-back named in the comments. `None`: nothing to take back.
pub(super) fn script_of(
    target: &Target,
    mut header: Vec<String>,
    backs: &[Back],
) -> crate::error::CommandResult<Option<String>> {
    let statements: Vec<Statement> = backs.iter().rev().flatten().cloned().collect();
    if statements.is_empty() {
        return Ok(None);
    }
    header.push(
        "Each statement puts one row as it was before that save, and only where the row still holds what the save \
         wrote: a row changed since is left alone, and its statement reports 0 rows."
            .to_owned(),
    );
    header.push(
        "Read it and run it by hand; the studio never runs it. Read the row counts it gives."
            .to_owned(),
    );
    if statements.iter().any(|s| s.text.starts_with("DELETE")) {
        header.push("Each DELETE removes the row that save added.".to_owned());
    }
    for (n, back) in backs.iter().enumerate() {
        if let Err(why) = back {
            header.push(format!(
                "NOT taken back here: statement {} of the save ({why}).",
                n + 1
            ));
        }
    }
    script::render(target.engine, &header, &statements).map(Some)
}
