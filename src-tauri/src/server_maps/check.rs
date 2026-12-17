//! What is wrong with an open server map ([`svmap_check`]).

use studio_formats::tables::Issue;
use studio_formats::world::svmap::{self, ServerMap};
use studio_formats::world::svmap_check;

use crate::error::{CommandError, CommandResult};

/// What is wrong with `now`, and how much of it `opened`, the file as it was opened, has already.
pub fn issues(opened: &[u8], now: &ServerMap) -> CommandResult<(Vec<Issue>, usize)> {
    Ok(svmap_check::issues(now, &svmap::read(opened)?))
}

/// The errors a refused save names.
const NAMED: usize = 3;

/// Refuses to save `bytes` over the map opened as `opened` when they have an error; else the new warnings, and how many
/// it had when it was opened.
pub fn before_save(opened: &[u8], bytes: &[u8]) -> CommandResult<(Vec<Issue>, usize)> {
    let (mut found, old) = issues(opened, &svmap::read(bytes)?)?;
    refuse_errors("the map", &found)?;
    found.truncate(found.len() - old);
    Ok((found, old))
}

/// Refuses to save `what` while one of `issues` is an error.
fn refuse_errors(what: &str, issues: &[Issue]) -> CommandResult<()> {
    let errors = issues.iter().filter(|i| i.severity == "error");
    let errors: Vec<&str> = errors.map(|i| i.message.as_str()).collect();
    if errors.is_empty() {
        return Ok(());
    }
    let named = errors.len().min(NAMED);
    let more = match errors.len() - named {
        0 => String::new(),
        more => format!("; and {more} more"),
    };
    Err(CommandError::new(
        "invalid_input",
        format!(
            "{what} cannot be saved: {}{more}",
            errors[..named].join("; ")
        ),
    ))
}
