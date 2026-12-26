//! Where an item is named in an old client's own tables: a merchant's goods, a quest's items, a product of the cash
//! shop, a set. What counts as naming it is what the rules call a reference to an item, read as the check of links
//! reads it ([`studio_formats::tables::links::users`]). A table is read as it is now: an open one with its edits, else
//! the change list's copy, else the pack's. It only reads.

use serde::Serialize;
use studio_formats::tables::labels::Target;
use studio_formats::tables::links::users;
use studio_formats::tables::{TableDocument, rules_for};
use tauri::AppHandle;

use super::links::{BrokenLink, Place, Unread, at_row};
use crate::error::CommandResult;
use crate::legacy::route::page_of::{PageAt, TablePages};
use crate::legacy::tables::{TableSet, list};
use crate::state::AppState;

/// The places sent to the window; [`Used::found`] counts all.
pub(crate) const SHOWN: usize = 500;

/// Where an item is named.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Used {
    /// The tables that name it, each with how often.
    pub tables: Vec<Place>,
    pub found: usize,
    /// The first places: the row of each (its key, or what it held, and its own name) and the field in it. A place is
    /// told as the check of links tells one, without its `why`.
    pub places: Vec<BrokenLink>,
    /// The tables that could not be read: what they name is not known.
    pub unread: Vec<Unread>,
}

/// A table to look in, or why it could not be read.
pub(crate) type Read = (Place, Result<TableDocument, String>);

/// Where the tables `read` name the item `key`.
pub(crate) fn used_in(read: Vec<Read>, pages: impl PageAt, key: u64) -> CommandResult<Used> {
    let mut out = Used::default();
    for (place, doc) in read {
        let doc = match doc {
            Ok(doc) => doc,
            Err(why) => {
                let title = place.title;
                out.unread.push(Unread { title, why });
                continue;
            }
        };
        let names_items = |r: &&studio_formats::tables::labels::RefRule| r.target == Target::Item;
        let Some(rules) =
            rules_for(&doc.schema_id).filter(|r| r.refs.iter().any(|r| names_items(&r)))
        else {
            continue;
        };
        let paths = users(&doc, rules, Target::Item, key, &|| false)?.unwrap_or_default();
        if paths.is_empty() {
            continue;
        }
        let (at, page) = (out.tables.len(), pages.at(place.entry));
        out.found += paths.len();
        out.tables.push(Place {
            found: paths.len(),
            ..place
        });
        let room = SHOWN.saturating_sub(out.places.len());
        for path in paths.into_iter().take(room) {
            out.places.push(at_row(&doc, page, at, path, String::new()));
        }
    }
    Ok(out)
}

/// Where the own tables of the old client `id`, those the game reads, name the item `key`.
pub(crate) fn item_used(state: &AppState, id: u64, key: u64) -> CommandResult<Used> {
    let archive = crate::commands::legacy_stage::client(state, id)?;
    let mut listed = list(state, id)?.tables;
    listed.retain(|t| matches!(t.set, TableSet::Game));
    let open = |entry: usize| {
        let tables = state.tables();
        let of_it = tables
            .iter()
            .find(|(_, d)| d.archive_id == id && d.entry == entry);
        of_it.map(|(table_id, _)| *table_id)
    };
    let mut pages = TablePages::of_client(state, id);
    let read = listed.into_iter().map(|table| {
        let doc = crate::commands::legacy_stage::table_told(state, &archive, id, table.entry);
        let doc = doc.map(|(doc, page)| {
            pages.read_in(table.entry, page);
            doc
        });
        let place = Place {
            title: table.path,
            table_id: open(table.entry),
            archive_id: Some(id),
            entry: table.entry,
            ..Place::default()
        };
        (place, doc)
    });
    let read: Vec<Read> = read.collect();
    used_in(read, &pages, key)
}

/// Where the tables of the open old client `id` name the item whose key is `key` (`type << 8 | id`). Reads only.
#[tauri::command]
pub async fn legacy_item_used(app: AppHandle, id: u64, key: u64) -> CommandResult<Used> {
    crate::state::on_state(&app, move |state| item_used(state, id, key)).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "used_tests.rs"]
mod tests;
