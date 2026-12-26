//! "Used by" of an effect: the rows that name its file, in an old client or in the project's packs, and what could not
//! be looked at, in words. A skill's effects are in the game's code and `Effect\SkillEffect.xml`, which the
//! studio does not read ([`studio_formats::tables::skill_effects`]).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::in_client;
use studio_formats::legacy::world;
use studio_formats::tables::effect_names::{EffectName, effect_key, effect_names};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Step, TableDocument};
use studio_formats::world::scene::WorldModel;
use tauri::AppHandle;

use super::files::{ClientTables, client_tables};
use super::links::at_row;
use crate::commands::models::read_bytes;
use crate::error::CommandResult;
use crate::legacy::changes;
use crate::legacy::route::page_of::PageAt;
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

/// Rows of one table sent to the window.
const SHOWN: usize = 40;

/// The rows of one table that play the effect.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserTable {
    pub title: String,
    /// The first of them in words: the row's number and name, and when it plays the effect.
    pub rows: Vec<String>,
    pub found: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectUsers {
    pub tables: Vec<UserTable>,
    /// What was not looked at, or says less than it seems.
    pub notes: Vec<String>,
}

impl EffectUsers {
    fn add(&mut self, title: &str, rows: Vec<String>) {
        if !rows.is_empty() {
            self.tables.push(UserTable {
                title: title.to_owned(),
                found: rows.len(),
                rows: rows.into_iter().take(SHOWN).collect(),
            });
        }
    }

    fn unread(&mut self, title: &str, why: &str) {
        self.notes.push(format!("{title} could not be read: {why}"));
    }

    /// The rows of `doc` that name the effect `key`.
    fn look(&mut self, title: &str, doc: &TableDocument, page: CodePage, key: &str) {
        let names = match effect_names(doc) {
            Ok(names) => names,
            Err(e) => return self.unread(title, &e.to_string()),
        };
        // A row can name one file for several things.
        let mut rows: BTreeMap<usize, (EffectName, Vec<&str>)> = BTreeMap::new();
        for name in names.into_iter().filter(|n| effect_key(&n.file) == key) {
            let what = name.what;
            let row = rows.entry(name.row).or_insert_with(|| (name, Vec::new()));
            row.1.push(what);
        }
        let words = |(name, what): &(EffectName, Vec<&str>)| match name.list {
            "" => what.join(", "),
            list => format!(
                "{}: {}",
                row_words(doc, page, list, name.row),
                what.join(", ")
            ),
        };
        self.add(title, rows.values().map(words).collect());
    }

    /// What no table says.
    fn finish(&mut self, key: &str) {
        self.notes.push(
            "Skills are not looked up: which effect a skill plays is in the game's program."
                .to_owned(),
        );
        self.notes.push(
            "The game's program can play an effect by its name too: an empty list does not mean that it is not used."
                .to_owned(),
        );
        let _ = key;
    }
}

/// The row in words: its key or number, and its name.
fn row_words(doc: &TableDocument, page: CodePage, list: &str, row: usize) -> String {
    let path = vec![Step::Field(list.to_owned()), Step::Index(row)];
    let at = at_row(doc, page, 0, path, String::new());
    let number = match &at.key {
        Some(key) => key.clone(),
        None => format!("row {row}"),
    };
    match at.name.filter(|name| !name.is_empty()) {
        Some(name) => format!("{number} {name}"),
        None => number,
    }
}

/// What plays the effect at `entry` of archive `archive_id`.
#[tauri::command]
pub async fn effect_users(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<EffectUsers> {
    on_state(&app, move |state| users(state, archive_id, entry)).await
}

/// [`effect_users`] on the app state.
pub(crate) fn users(state: &AppState, archive_id: u64, entry: usize) -> CommandResult<EffectUsers> {
    let archive = state.archive(archive_id)?;
    let key = effect_key(&archive.pack.display_name(entry));
    let mut found = EffectUsers::default();
    of_client(state, (archive_id, &archive), &key, &mut found)?;
    found.finish(&key);
    Ok(found)
}

/// shortcut: an effect renamed in the change list is looked for by its old name; upgrade if "Used by" must follow it.
fn of_client(
    state: &AppState,
    (id, archive): (u64, &Arc<OpenArchive>),
    key: &str,
    found: &mut EffectUsers,
) -> CommandResult<()> {
    let staged = changes::looked_at(archive, &changes::work_of(state, archive)?)?.changes;
    let after = changes::after_save(archive.pack.client().index(), &staged);
    let ends = |path: &str, with: &[&str]| {
        let lower = path.to_ascii_lowercase();
        with.iter().any(|end| lower.ends_with(end))
    };
    let skills = |path: &str| {
        false && path.to_ascii_lowercase().contains("skill") && ends(path, &[".sdata"])
    };
    let wanted = |path: &str| skills(path) || ends(path, &[".mon", ".itm"]);
    let never = AtomicBool::new(false);
    let tables = client_tables(
        state,
        (id, archive),
        &after,
        &wanted,
        &never,
        &mut |_, _| {},
    )?;
    let Some(ClientTables {
        tables,
        unread,
        moved,
        pages,
        ..
    }) = tables
    else {
        return Ok(());
    };
    for (place, path, doc) in &tables {
        // Its rows are named as the table itself shows them.
        found.look(path, doc, pages.at(place.entry), key);
    }
    for table in unread {
        found.unread(&table.title, &table.why);
    }
    let episode8 = archive.pack.client().index().version == 1;
    let entries = archive.pack.entries().iter().enumerate();
    for (at, _) in entries.filter(|(_, e)| e.id != 0) {
        let name = match moved.get(&at) {
            Some(None) => continue,
            Some(Some(now)) => now.clone(),
            None => archive.pack.display_name(at),
        };
        if !ends(&name, &[".wld"]) {
            continue;
        }
        let title = in_client(&name).to_owned();
        let read = read_bytes(archive, at, state.staged_replacement(id, at))
            .map_err(|e| e.message)
            .and_then(|b| world::read(&title, &b, episode8).map_err(|e| e.to_string()));
        match read {
            Ok(opened) => {
                if let WorldModel::World(w) = opened.value
                    && effect_key(&decode_ansi(&w.effect_file)) == key
                {
                    found.add(&title, vec![placed(w.effects.len())]);
                }
            }
            Err(why) => found.unread(&title, &why),
        }
    }
    let new = after.added.iter().map(|(path, _)| decode_ansi(path));
    let new = new
        .filter(|path| ends(path, &[".mon", ".itm", ".wld"]))
        .count();
    if new > 0 {
        found.notes.push(format!(
            "{new} new lists and maps of the change list are not looked at before the client is saved."
        ));
    }
    Ok(())
}

fn placed(places: usize) -> String {
    match places {
        1 => "1 placed effect".to_owned(),
        n => format!("{n} placed effects"),
    }
}

#[cfg(test)]
#[path = "effect_users_tests.rs"]
mod tests;
