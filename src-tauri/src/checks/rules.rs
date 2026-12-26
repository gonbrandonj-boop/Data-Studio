//! The tables of a client against the client's own rules ([`Session::validate`]): what the game would refuse (a list
//! of the wrong length, a number two rows have in a table it rejects for that) and what it would read in another way
//! than the table looks (a number two rows have of which it finds one, a row whose number is not its place). One
//! table's own Problems says the same of the table in front; this says it of all the tables the game reads, each as it
//! is now: an open one with its edits, else the change list's copy, else the pack's.

use std::sync::atomic::{AtomicBool, Ordering};

use studio_formats::tables::Issue;
use studio_formats::tables::session::Session;
use studio_formats::tables::text::CodePage;
use tauri::AppHandle;

use super::links::{BrokenLink, EVENT, LinkCheck, Place, SHOWN, Unread, at_row};
use super::start;
use crate::commands::legacy_stage::{client, with_table};
use crate::error::CommandResult;
use crate::legacy::tables::{TableSet, list};
use crate::state::AppState;

const LABEL: &str = "Check tables";
/// Said of a table that was read and that the studio knows no rules of the client for.
const NO_RULES: &str = "the studio knows no rules of the client for this table";

/// What one table's rules found: all of it counted, and its first lines for the list.
struct Found {
    errors: usize,
    warnings: usize,
    lines: Vec<BrokenLink>,
}

/// The problems of `session`'s table as lines of the table at `table` in the list, at most `room` of them. `None`: the
/// studio knows no rules for it.
fn found_in(session: &Session, page: CodePage, table: usize, room: usize) -> Option<Found> {
    session.rules?;
    let issues: Vec<Issue> = session.validate();
    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let line = |issue: Issue| BrokenLink {
        severity: Some(issue.severity),
        ..at_row(&session.doc, page, table, issue.path, issue.message)
    };
    Some(Found {
        errors,
        warnings: issues.len() - errors,
        lines: issues.into_iter().take(room).map(line).collect(),
    })
}

/// The problems of the old client `id`'s own tables, those the game reads. `checked` counts the tables looked at,
/// `found` all problems and `errors` those of them the client refuses a table for.
pub(crate) fn check_client(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<LinkCheck>> {
    let archive = client(state, id)?;
    let mut listed = list(state, id)?.tables;
    listed.retain(|t| matches!(t.set, TableSet::Game));
    let total = listed.len();
    let mut out = LinkCheck::default();
    for (done, table) in listed.into_iter().enumerate() {
        tell(done, total);
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let (at, room) = (out.tables.len(), SHOWN - out.broken.len());
        // Its rows are named in the page the table itself is shown in.
        let looked = with_table(state, &archive, id, table.entry, |session| {
            found_in(session, session.code_page, at, room)
        });
        let found = match looked {
            Ok(Some(found)) => found,
            Ok(None) => {
                out.unread.push(Unread {
                    title: table.path,
                    why: NO_RULES.to_owned(),
                });
                continue;
            }
            Err(why) => {
                out.unread.push(Unread {
                    title: table.path,
                    why,
                });
                continue;
            }
        };
        out.checked += 1;
        out.errors += found.errors;
        out.found += found.errors + found.warnings;
        if found.errors + found.warnings == 0 {
            continue;
        }
        out.broken.extend(found.lines);
        out.tables.push(Place {
            title: table.path,
            archive_id: Some(id),
            entry: table.entry,
            found: found.errors + found.warnings,
            ..Place::default()
        });
    }
    tell(total, total);
    Ok(Some(out))
}

fn summary(check: &LinkCheck) -> String {
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    format!(
        "{} checked, {}, {}",
        count(check.checked, "table"),
        count(check.errors, "error"),
        count(check.found - check.errors, "warning")
    )
}

/// The same in the tables of the open old client `id`.
#[tauri::command]
pub async fn rules_check_client(app: AppHandle, id: u64) -> CommandResult<u64> {
    Ok(start(app, LABEL, EVENT, move |state, cancel, tell| {
        let check = check_client(state, id, cancel, tell)?;
        Ok(check.map(|c| {
            let words = summary(&c);
            (c, words)
        }))
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "rules_tests.rs"]
mod tests;
