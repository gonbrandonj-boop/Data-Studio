//! What an old client's own tables say of its episode. The index says only whether a client is Episode 8's (its
//! version is 1) or one of Episodes 4, 5 and 6 (version 0: [`super::save::episode_of`] names none of them). A table
//! that has a form of its own in each episode says more: the bytes a row, the levels a skill, its envelope
//! ([`episode::form`], as the table's Format menu ticks it). This reads each of them as it is now and says which
//! episodes every table fits. It names an episode only when the tables do, and it writes nothing.

use serde::Serialize;
use studio_formats::sdata::Kind;
use studio_formats::sdata::envelope;
use studio_formats::sdata::episode::{self, Episode, Target};
use tauri::AppHandle;

use super::route;
use super::tables::{TableSet, list};
use crate::error::CommandResult;
use crate::state::AppState;

/// What one table says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSays {
    /// As the client's tree shows it.
    pub path: String,
    /// Its form in words, as the Format menu has it; several when the envelope decides between none of them.
    pub form: String,
    /// The episodes whose clients hold a table of this form, lowest first.
    pub episodes: Vec<u32>,
    /// Its form is an episode's, its envelope is not that episode's: the episodes are those of the form alone.
    pub other_envelope: bool,
}

/// A table that has a form in each episode and says nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Silent {
    pub path: String,
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    /// What the index alone says.
    pub index: String,
    pub tables: Vec<TableSays>,
    pub silent: Vec<Silent>,
    /// The episodes every table fits, lowest first; empty when they fit no one episode, or when none says anything.
    pub fits: Vec<u32>,
    pub conclusion: String,
}

fn number(episode: Episode) -> u32 {
    match episode {
        Episode::Ep4 => 4,
        Episode::Ep5 => 5,
        Episode::Ep6 => 6,
        Episode::Ep8 => 8,
    }
}

/// "Episode 4", "Episode 5 or 6", "Episode 4, 5 or 6".
fn named(episodes: &[u32]) -> String {
    let all: Vec<String> = episodes.iter().map(u32::to_string).collect();
    match all.split_last() {
        Some((last, [])) => format!("Episode {last}"),
        Some((last, rest)) => format!("Episode {} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

fn leaf(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// What the table `path` of `kind` says, its bytes being `bytes`; `None` when they are none of the forms of `kind`.
fn says(kind: Kind, path: &str, bytes: Vec<u8>) -> Option<TableSays> {
    let sealed = envelope::is_enveloped(&bytes);
    let form = episode::form(kind, &[(leaf(path).to_owned(), bytes)])?;
    let formats = episode::formats(kind);
    let alike = |f: &&Vec<&'static Target>| form.targets.contains(&f[0].id);
    let of_envelope =
        |f: &&Vec<&'static Target>| episode::sealed(f[0].episode, f[0].file) == sealed;
    // Of the formats of its form, the one of its envelope (a plain 81-byte Item.SData is Episode 4's, a sealed one
    // Episode 5's); with another envelope than any of them has, all of its form.
    let own: Vec<&Vec<&'static Target>> = formats.iter().filter(alike).collect();
    let exact: Vec<&Vec<&'static Target>> = own.iter().copied().filter(of_envelope).collect();
    let told = if exact.is_empty() { &own } else { &exact };
    let mut episodes: Vec<u32> = (told.iter())
        .flat_map(|f| f.iter().map(|t| number(t.episode)))
        .collect();
    episodes.sort_unstable();
    episodes.dedup();
    let labels: Vec<String> = told.iter().map(|f| episode::label_of(f)).collect();
    (!episodes.is_empty()).then(|| TableSays {
        path: path.to_owned(),
        form: labels.join("; or "),
        episodes,
        other_envelope: exact.is_empty(),
    })
}

/// The episodes every table of `tables` fits, and the sentence that says so. `ep8`: the index is Episode 8's, which
/// settles it for the tables that fit Episode 8 among others; an index that is not Episode 8's leaves Episode 8 out.
fn conclude(ep8: bool, tables: &[TableSays]) -> (Vec<u32>, String) {
    let Some((first, rest)) = tables.split_first() else {
        let words = match ep8 {
            true => {
                "The index says Episode 8. No table of this client tells an episode by its own form."
            }
            false => "No table of this client has a form that tells an episode.",
        };
        return (if ep8 { vec![8] } else { Vec::new() }, words.to_owned());
    };
    let mut all = first.episodes.clone();
    for table in rest {
        all.retain(|e| table.episodes.contains(e));
    }
    let (count, fit) = match tables.len() {
        1 => ("The one table that tells".to_owned(), "fits"),
        n => (format!("All {n} tables that tell"), "fit"),
    };
    let by_index: Vec<u32> = all.iter().copied().filter(|e| (*e == 8) == ep8).collect();
    let words = match (&all[..], &by_index[..]) {
        ([], _) => {
            let each: Vec<String> = (tables.iter())
                .map(|t| format!("{} is {}'s", leaf(&t.path), named(&t.episodes)))
                .collect();
            format!(
                "The tables fit no one episode: {}. This is a client put together from several, or one changed by \
                 hand. Each table is read and saved in its own form.",
                each.join(", ")
            )
        }
        (all, []) => {
            let index = if ep8 {
                "Episode 8's"
            } else {
                "not Episode 8's"
            };
            return (
                all.to_vec(),
                format!(
                    "{count} {fit} {}, and the index is {index}: a client put together from two, or one changed by \
                     hand.",
                    named(all)
                ),
            );
        }
        (_, [8]) => format!(
            "The index says Episode 8, and {} {fit} it.",
            count.to_lowercase()
        ),
        (_, [one]) => format!("{count} {fit} Episode {one}."),
        (_, several) => format!(
            "{count} {fit} {}: nothing in them tells these apart.",
            named(several)
        ),
    };
    (by_index, words)
}

/// What the tables of the open old client `id` say of its episode, each read as it is now (the change list's copy,
/// else the pack's).
pub(crate) fn evidence(state: &AppState, id: u64) -> CommandResult<Evidence> {
    let archive = super::super::commands::legacy_stage::client(state, id)?;
    let version = archive.pack.client().index().version;
    let ep8 = super::save::episode_of(archive.pack.client().index()) == Some(8);
    let index = match (ep8, version) {
        (true, _) => "The index is Episode 8's (version 1).".to_owned(),
        (false, 0) => {
            "The index is that of Episodes 4, 5 and 6 (version 0): it tells none of them apart."
                .to_owned()
        }
        (false, v) => format!("The index has version {v}, which no known client has."),
    };
    let mut out = Evidence {
        index,
        ..Evidence::default()
    };
    for table in list(state, id)?.tables {
        if !matches!(table.set, TableSet::Game) {
            continue;
        }
        let kind = Kind::of_file(leaf(&table.path)).filter(|k| !episode::targets(*k).is_empty());
        let Some(kind) = kind else {
            continue;
        };
        // Episode 8's quests are read with their text file beside them and have no form of their own to tell by
        // (`table_format/switch.rs` `client_warning`).
        if ep8 && kind == Kind::NpcQuest {
            continue;
        }
        match route::bytes_now(state, id, table.entry) {
            Ok(bytes) => match says(kind, &table.path, bytes) {
                Some(table) => out.tables.push(table),
                None => out.silent.push(Silent {
                    path: table.path,
                    why: "its bytes are none of the forms the studio knows for this table"
                        .to_owned(),
                }),
            },
            Err(e) => out.silent.push(Silent {
                path: table.path,
                why: e.message,
            }),
        }
    }
    (out.fits, out.conclusion) = conclude(ep8, &out.tables);
    Ok(out)
}

/// [`evidence`] of the open old client `id`.
#[tauri::command]
pub async fn legacy_client_evidence(app: AppHandle, id: u64) -> CommandResult<Evidence> {
    crate::state::on_state(&app, move |state| evidence(state, id)).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "evidence_tests.rs"]
mod tests;
